//! Windows-provided WinRT integration. Only x64 links these Windows 8+ APIs;
//! the Windows 7 x86 portable image retains its existing imports.
use super::*;

pub struct UpdateResult {
    pub available: bool,
    pub product_id: String,
}
#[cfg(target_arch = "x86_64")]
pub struct UpdateQuery {
    updates: windows::Foundation::IAsyncOperation<
        windows::Foundation::Collections::IVectorView<windows::Services::Store::StorePackageUpdate>,
    >,
    product: windows::Foundation::IAsyncOperation<windows::Services::Store::StoreProductResult>,
    _context: windows::Services::Store::StoreContext,
}
#[cfg(target_arch = "x86")]
pub struct UpdateQuery;
impl Drop for UpdateQuery {
    fn drop(&mut self) {
        #[cfg(target_arch = "x86_64")]
        {
            let _ = self.updates.Cancel();
            let _ = self.product.Cancel();
        }
    }
}

/// Public servicing requires the actual Store signature and TypingVE identity.
pub fn check_updates(
    owner: HWND,
    sender: std::sync::mpsc::Sender<Result<UpdateResult, Message>>,
) -> Result<Option<UpdateQuery>, Message> {
    #[cfg(target_arch = "x86_64")]
    {
        use windows::{
            ApplicationModel::{Package, PackageSignatureKind},
            Foundation::{AsyncOperationCompletedHandler, Collections::IVectorView},
            Services::Store::{StoreContext, StorePackageUpdate, StoreProductResult},
            Win32::{Foundation::HWND as NativeWindow, UI::Shell::IInitializeWithWindow},
            core::ComInterface,
        };
        let operation = || -> windows::core::Result<Option<UpdateQuery>> {
            let package = Package::Current()?;
            let identity = package.Id()?;
            if package.SignatureKind()? != PackageSignatureKind::Store
                || identity.Name()? != "Aldetl.TypingVE"
                || identity.Publisher()? != "CN=D18194CF-8595-48EE-A85D-F545DAD0F6C8"
            {
                return Ok(None);
            }
            let context = StoreContext::GetDefault()?;
            let initialize: IInitializeWithWindow = context.cast()?;
            unsafe {
                initialize.Initialize(NativeWindow(owner))?;
            }
            let request = context.GetAppAndOptionalStorePackageUpdatesAsync()?;
            let product = match context.GetStoreProductForCurrentAppAsync() {
                Ok(product) => product,
                Err(error) => {
                    let _ = request.Cancel();
                    return Err(error);
                }
            };
            let pending = UpdateQuery {
                updates: request,
                product,
                _context: context,
            };
            // Join two completed results without blocking either UI or callbacks.
            // The verified Store supplies the product destination for this app.
            type Results = (Option<bool>, Option<String>, bool);
            let results = Arc::new(Mutex::new((None, None, false)));
            fn finish(
                results: &Mutex<Results>,
                sender: &std::sync::mpsc::Sender<Result<UpdateResult, Message>>,
                availability: Option<bool>,
                product: Option<String>,
                error: Option<windows::core::Error>,
            ) {
                let mut state = results.lock().unwrap();
                if state.2 {
                    return;
                }
                if let Some(error) = error {
                    state.2 = true;
                    let _ = sender.send(Err(msg!(
                        "updates.store_error",
                        "Microsoft Store check failed: {error}",
                        error = error.to_string()
                    )));
                    return;
                }
                if availability.is_some() {
                    state.0 = availability;
                }
                if product.is_some() {
                    state.1 = product;
                }
                if let (Some(available), Some(product_id)) = (state.0, state.1.clone()) {
                    state.2 = true;
                    let _ = sender.send(Ok(UpdateResult {
                        available,
                        product_id,
                    }));
                }
            }
            let available_results = results.clone();
            let available_sender = sender.clone();
            pending
                .updates
                .SetCompleted(&AsyncOperationCompletedHandler::<
                    IVectorView<StorePackageUpdate>,
                >::new(move |operation, _| {
                    let result = operation
                        .as_ref()
                        .ok_or_else(windows::core::Error::from_win32)
                        .and_then(|operation| operation.GetResults())
                        .and_then(|packages| packages.Size())
                        .map(|count| count != 0);
                    match result {
                        Ok(available) => finish(
                            &available_results,
                            &available_sender,
                            Some(available),
                            None,
                            None,
                        ),
                        Err(error) => finish(
                            &available_results,
                            &available_sender,
                            None,
                            None,
                            Some(error),
                        ),
                    }
                    Ok(())
                }))?;
            pending.product.SetCompleted(
                &AsyncOperationCompletedHandler::<StoreProductResult>::new(move |operation, _| {
                    let result = operation
                        .as_ref()
                        .ok_or_else(windows::core::Error::from_win32)
                        .and_then(|operation| operation.GetResults())
                        .and_then(|result| result.Product())
                        .and_then(|product| product.StoreId())
                        .and_then(|id| {
                            let id = id.to_string();
                            if id.len() == 12
                                && id
                                    .bytes()
                                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
                            {
                                Ok(id)
                            } else {
                                Err(windows::core::Error::new(
                                    windows::core::HRESULT(0x8007000du32 as i32),
                                    "Invalid Store product identity".into(),
                                ))
                            }
                        });
                    match result {
                        Ok(id) => finish(&results, &sender, None, Some(id), None),
                        Err(error) => finish(&results, &sender, None, None, Some(error)),
                    }
                    Ok(())
                }),
            )?;
            Ok(Some(pending))
        };
        operation().map_err(|error| {
            msg!(
                "updates.store_error",
                "Microsoft Store check failed: {error}",
                error = error.to_string()
            )
        })
    }
    #[cfg(target_arch = "x86")]
    {
        let _ = (owner, sender);
        Ok(None)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "x86", expect(dead_code, reason = "MSIX is x64-only"))]
pub enum StartupState {
    Disabled,
    Enabled,
    DisabledByUser,
    DisabledByPolicy,
    EnabledByPolicy,
}

// The UI apartment must outlive package-service calls and host cleanup.
pub struct Runtime {
    initialized: bool,
    _thread: std::marker::PhantomData<*mut ()>,
}
impl Runtime {
    pub fn initialize(packaged: bool) -> Result<Self, Message> {
        #[cfg(target_arch = "x86_64")]
        if packaged {
            unsafe {
                windows::Win32::System::WinRT::RoInitialize(
                    windows::Win32::System::WinRT::RO_INIT_SINGLETHREADED,
                )
            }
            .map_err(|error| {
                msg!(
                    "store.runtime_error",
                    "Cannot initialize Windows package services: {error}",
                    error = error.to_string()
                )
            })?;
        }
        Ok(Self {
            initialized: packaged,
            _thread: std::marker::PhantomData,
        })
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        #[cfg(target_arch = "x86_64")]
        if self.initialized {
            unsafe {
                windows::Win32::System::WinRT::RoUninitialize();
            }
        }
        #[cfg(target_arch = "x86")]
        let _ = self.initialized;
    }
}

#[cfg(target_arch = "x86_64")]
mod native {
    use super::*;
    use windows::{
        ApplicationModel::{StartupTask, StartupTaskState},
        Storage::ApplicationData,
        Win32::System::WinRT::*,
    };

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe {
                RoUninitialize();
            }
        }
    }

    fn initialized(multithreaded: bool) -> windows::core::Result<Apartment> {
        unsafe {
            RoInitialize(if multithreaded {
                RO_INIT_MULTITHREADED
            } else {
                RO_INIT_SINGLETHREADED
            })?;
        }
        Ok(Apartment)
    }
    pub fn local_cache() -> windows::core::Result<PathBuf> {
        Ok(PathBuf::from(
            ApplicationData::Current()?
                .LocalCacheFolder()?
                .Path()?
                .to_os_string(),
        ))
    }
    pub fn startup(enabled: Option<bool>) -> windows::core::Result<StartupState> {
        let _apartment = initialized(true)?;
        let task = StartupTask::GetAsync(&"TypingStartup".into())?.get()?;
        if let Some(enabled) = enabled {
            if enabled {
                task.RequestEnableAsync()?.get()?;
            } else {
                task.Disable()?;
            }
        }
        let state = task.State()?;
        Ok(match state {
            StartupTaskState::Disabled => StartupState::Disabled,
            StartupTaskState::Enabled => StartupState::Enabled,
            StartupTaskState::DisabledByUser => StartupState::DisabledByUser,
            StartupTaskState::DisabledByPolicy => StartupState::DisabledByPolicy,
            StartupTaskState::EnabledByPolicy => StartupState::EnabledByPolicy,
            _ => {
                return Err(windows::core::Error::from(windows::core::HRESULT(
                    0x80004005u32 as i32,
                )));
            }
        })
    }
}

pub fn local_cache() -> Result<PathBuf, Message> {
    #[cfg(target_arch = "x86_64")]
    {
        native::local_cache().map_err(|e| {
            msg!(
                "store.cache_error",
                "Cannot locate the package's local cache folder: {error}",
                error = e.to_string()
            )
        })
    }
    #[cfg(target_arch = "x86")]
    {
        Err(msg!(
            "store.x64_required",
            "The installed MSIX edition requires Windows x64."
        ))
    }
}

pub fn startup(enabled: Option<bool>) -> Result<StartupState, Message> {
    #[cfg(target_arch = "x86_64")]
    {
        native::startup(enabled).map_err(|e| {
            msg!(
                "store.startup_error",
                "Windows startup task operation failed: {error}",
                error = e.to_string()
            )
        })
    }
    #[cfg(target_arch = "x86")]
    {
        let _ = enabled;
        Err(msg!(
            "store.x64_required",
            "The installed MSIX edition requires Windows x64."
        ))
    }
}
