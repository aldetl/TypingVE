#define UNICODE
#define _UNICODE
#include <windows.h>
#include <commctrl.h>
#include <stdio.h>
#include <wchar.h>

static HWND client, state_page;
static PROCESS_INFORMATION child_process;
static int failures, control_down;
static void dump(void);
#define CHECK(c) do { if(!(c)) { fwprintf(stderr,L"FAIL keyboard state line %d: %S (%lu)\n",__LINE__,#c,GetLastError());dump();failures++;goto cleanup; } } while(0)
static void dump(void) {
    wchar_t content[8192];fwprintf(stderr,L"Foreground=%p client=%p\n",GetForegroundWindow(),client);
    if(!state_page)return;
    const int ids[]={2204,2206,2208};
    for(unsigned i=0;i<ARRAYSIZE(ids);i++){SendMessageW(GetDlgItem(state_page,ids[i]),WM_GETTEXT,ARRAYSIZE(content),(LPARAM)content);fwprintf(stderr,L"CONTROL %d: %s\n",ids[i],content);}
}
static void pump(DWORD ms) {
    ULONGLONG end=GetTickCount64()+ms;
    do { MSG message;while(PeekMessageW(&message,NULL,0,0,PM_REMOVE)){TranslateMessage(&message);DispatchMessageW(&message);}
        if(GetTickCount64()>=end)break;MsgWaitForMultipleObjects(0,NULL,FALSE,5,QS_ALLINPUT);
    }while(1);
}
static BOOL CALLBACK find(HWND window,LPARAM unused) {
    DWORD pid=0;wchar_t name[128];(void)unused;GetWindowThreadProcessId(window,&pid);GetClassNameW(window,name,128);
    if(pid==child_process.dwProcessId&&wcscmp(name,L"TypingWindowsClient")==0)client=window;return TRUE;
}
static int foreground(void) {
    DWORD own=GetCurrentThreadId(),target=GetWindowThreadProcessId(client,NULL);
    for(int tries=0;tries<40;tries++) {
        DWORD current=GetWindowThreadProcessId(GetForegroundWindow(),NULL);
        int attach_current=current&&current!=own&&current!=target;
        int attached_current=attach_current&&AttachThreadInput(own,current,TRUE);
        int attached_target=target!=own&&AttachThreadInput(own,target,TRUE);
        SetForegroundWindow(client);SetActiveWindow(client);
        if(attached_target)AttachThreadInput(own,target,FALSE);
        if(attached_current)AttachThreadInput(own,current,FALSE);
        pump(25);if(GetForegroundWindow()==client)return 1;
    }return 0;
}
static int locked(void) {
    DWORD pid=0;wchar_t path[4096];DWORD length=ARRAYSIZE(path);GetWindowThreadProcessId(GetForegroundWindow(),&pid);
    HANDLE process=OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,FALSE,pid);if(!process)return 0;
    int ok=QueryFullProcessImageNameW(process,0,path,&length);CloseHandle(process);
    return ok&&(wcsstr(path,L"\\LockApp.exe")||wcsstr(path,L"\\LogonUI.exe"));
}
static int contains(HWND window,const wchar_t *value) {
    wchar_t content[8192];SendMessageW(window,WM_GETTEXT,ARRAYSIZE(content),(LPARAM)content);return wcsstr(content,value)!=NULL;
}
static int wait_text(HWND window,const wchar_t *value) {
    ULONGLONG end=GetTickCount64()+5000;
    do { if(contains(window,value))return 1;pump(20); }while(GetTickCount64()<end);return 0;
}
static void click(int id) { PostMessageW(client,WM_COMMAND,MAKEWPARAM(id,BN_CLICKED),(LPARAM)GetDlgItem(state_page,id));pump(100); }
static int row_text(HWND list,int index,int column,wchar_t *buffer,int capacity) {
    SIZE_T copied=0;LVITEMW item={0};SIZE_T size=sizeof(item)+(SIZE_T)capacity*sizeof(wchar_t);
    void *remote=VirtualAllocEx(child_process.hProcess,NULL,size,MEM_COMMIT|MEM_RESERVE,PAGE_READWRITE);if(!remote)return 0;
    item.iSubItem=column;item.pszText=(wchar_t*)((BYTE*)remote+sizeof(item));item.cchTextMax=capacity;
    int ok=WriteProcessMemory(child_process.hProcess,remote,&item,sizeof(item),&copied);
    if(ok){SendMessageW(list,LVM_GETITEMTEXTW,(WPARAM)index,(LPARAM)remote);ok=ReadProcessMemory(child_process.hProcess,item.pszText,buffer,(SIZE_T)capacity*sizeof(wchar_t),&copied);}
    VirtualFreeEx(child_process.hProcess,remote,0,MEM_RELEASE);return ok;
}
static int ctrl_row(HWND list,const wchar_t *system,const wchar_t *app,const wchar_t *match) {
    wchar_t value[256];int rows=(int)SendMessageW(list,LVM_GETITEMCOUNT,0,0);
    for(int index=0;index<rows;index++) {
        if(!row_text(list,index,0,value,ARRAYSIZE(value)))return 0;
        if(wcscmp(value,L"Left Ctrl")!=0)continue;
        return row_text(list,index,1,value,ARRAYSIZE(value))&&wcscmp(value,system)==0&&
            row_text(list,index,2,value,ARRAYSIZE(value))&&wcscmp(value,app)==0&&
            row_text(list,index,3,value,ARRAYSIZE(value))&&wcscmp(value,match)==0;
    }return 0;
}
static int send_ctrl(int down) {
    INPUT input={0};input.type=INPUT_KEYBOARD;input.ki.wVk=VK_LCONTROL;input.ki.dwFlags=down?0:KEYEVENTF_KEYUP;
    if(SendInput(1,&input,sizeof(input))!=1)return 0;control_down=down;pump(400);return 1;
}
static int tap_key(WORD key) {
    INPUT events[2]={0};events[0].type=INPUT_KEYBOARD;events[0].ki.wVk=key;
    events[1]=events[0];events[1].ki.dwFlags=KEYEVENTF_KEYUP;
    return SendInput(2,events,sizeof(INPUT))==2;
}
static int select_tab(HWND tabs,int index) {
    for(int tries=0;tries<10;tries++) {
        int current=(int)SendMessageW(tabs,TCM_GETCURSEL,0,0);
        if(current==index)return 1;
        SendMessageW(tabs,WM_KEYDOWN,current<index?VK_RIGHT:VK_LEFT,0);pump(80);
    }return 0;
}
static int block_fits(HWND block) {
    RECT rect={0};TEXTMETRICW metrics={0};HDC dc=GetDC(block);HFONT font=(HFONT)SendMessageW(block,WM_GETFONT,0,0);
    HGDIOBJ old=SelectObject(dc,font);int ok=GetTextMetricsW(dc,&metrics);SelectObject(dc,old);ReleaseDC(block,dc);
    SendMessageW(block,EM_GETRECT,0,(LPARAM)&rect);
    return ok&&rect.bottom-rect.top>=SendMessageW(block,EM_GETLINECOUNT,0,0)*metrics.tmHeight;
}
static ULONGLONG cpu_time(void) {
    FILETIME created,ended,kernel,user;ULARGE_INTEGER k,u;
    if(!GetProcessTimes(child_process.hProcess,&created,&ended,&kernel,&user))return 0;
    k.LowPart=kernel.dwLowDateTime;k.HighPart=kernel.dwHighDateTime;u.LowPart=user.dwLowDateTime;u.HighPart=user.dwHighDateTime;
    return k.QuadPart+u.QuadPart;
}
static void sampler_cost(void) {
    LARGE_INTEGER start,end,frequency;volatile SHORT observed=0;QueryPerformanceFrequency(&frequency);QueryPerformanceCounter(&start);
    for(int sweep=0;sweep<100;sweep++)for(int key=1;key<=254;key++){
        if(key==1||key==2||key==4||key==5||key==6||key==VK_SHIFT||key==VK_CONTROL||key==VK_MENU)continue;
        observed=GetAsyncKeyState(key);
    }
    QueryPerformanceCounter(&end);(void)observed;
    printf("OBSERVATION native sampling: %.3f ms/sweep (100 complete sweeps)\n",(double)(end.QuadPart-start.QuadPart)*10.0/(double)frequency.QuadPart);
}
static int capture(const wchar_t *path) {
    RECT rect={0};GetClientRect(client,&rect);HDC dc=GetDC(client),memory=CreateCompatibleDC(dc);
    HBITMAP bitmap=CreateCompatibleBitmap(dc,rect.right,rect.bottom);HGDIOBJ old=SelectObject(memory,bitmap);
    int ok=PrintWindow(client,memory,PW_CLIENTONLY);BITMAPINFO info={0};info.bmiHeader.biSize=sizeof(BITMAPINFOHEADER);
    info.bmiHeader.biWidth=rect.right;info.bmiHeader.biHeight=rect.bottom;info.bmiHeader.biPlanes=1;info.bmiHeader.biBitCount=32;
    DWORD size=(DWORD)(rect.right*rect.bottom*4);void *pixels=HeapAlloc(GetProcessHeap(),0,size);SelectObject(memory,old);
    if(!pixels)ok=0;else if(!GetDIBits(memory,bitmap,0,(UINT)rect.bottom,pixels,&info,DIB_RGB_COLORS))ok=0;
    FILE *file=NULL;if(ok&&_wfopen_s(&file,path,L"wb")==0&&file){BITMAPFILEHEADER header={0};header.bfType=0x4d42;
        header.bfOffBits=sizeof(header)+sizeof(info.bmiHeader);header.bfSize=header.bfOffBits+size;
        ok=fwrite(&header,1,sizeof(header),file)==sizeof(header)&&fwrite(&info.bmiHeader,1,sizeof(info.bmiHeader),file)==sizeof(info.bmiHeader)&&fwrite(pixels,1,size,file)==size;fclose(file);
    }else ok=0;
    if(pixels)HeapFree(GetProcessHeap(),0,pixels);DeleteObject(bitmap);DeleteDC(memory);ReleaseDC(client,dc);return ok;
}
int wmain(int argc,wchar_t **argv) {
    STARTUPINFOW startup={0};wchar_t config[4096],command[16384],image[4096],frozen[8192],later[8192];FILE *file=NULL;
    HWND tabs=NULL,list=NULL,mode=NULL,summary=NULL,result=NULL,view=NULL;UINT dpi=96;DWORD exit_code=99;
    if(argc!=4){fwprintf(stderr,L"Usage: keyboard_state_ui HOST DLL OWNED_TEST_DIRECTORY\n");return 2;}
    if(locked()){fwprintf(stderr,L"Windows is locked; native desktop test skipped.\n");return 77;}
    if(GetAsyncKeyState(VK_CONTROL)&0x8000){fwprintf(stderr,L"Control already held; test skipped.\n");return 77;}
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    swprintf_s(config,ARRAYSIZE(config),L"%s/configuration.ini",argv[3]);CHECK(_wfopen_s(&file,config,L"wb")==0&&file);
    CHECK(fputs("[common]\nhotkey=Control+Shift+F12\nmode_auto_exit=off\n[modekeys]\nCapsLock=mode\nLMenu=mode\nI=Up\n",file)>=0);CHECK(fclose(file)==0);file=NULL;
    swprintf_s(command,ARRAYSIZE(command),L"\"%s\" --inputsim \"%s\" --config \"%s\" --state \"%s/window.txt\" --log \"%s/test.log\"",argv[1],argv[2],config,argv[3],argv[3]);
    startup.cb=sizeof(startup);startup.dwFlags=STARTF_USESHOWWINDOW;startup.wShowWindow=SW_HIDE;
    CHECK(CreateProcessW(argv[1],command,NULL,NULL,FALSE,CREATE_NO_WINDOW,NULL,NULL,&startup,&child_process));
    for(int tries=0;tries<100&&!client;tries++){EnumWindows(find,0);pump(30);}CHECK(client&&wait_text(client,L"Enabled"));
    PostMessageW(client,WM_COMMAND,1004,0);pump(200);CHECK(foreground());
    tabs=GetDlgItem(client,2000);CHECK(tabs&&SendMessageW(tabs,TCM_GETITEMCOUNT,0,0)==5);
    SendMessageW(tabs,WM_KEYDOWN,VK_RIGHT,0);SendMessageW(tabs,WM_KEYDOWN,VK_RIGHT,0);pump(450);
    state_page=FindWindowExW(client,NULL,L"TypingPage",L"State");CHECK(state_page&&IsWindowVisible(state_page));
    list=GetDlgItem(state_page,2211);mode=GetDlgItem(state_page,2208);summary=GetDlgItem(state_page,2204);result=GetDlgItem(state_page,2206);view=GetDlgItem(state_page,2203);
    CHECK(list&&mode&&summary&&result&&view);CHECK(SendMessageW((HWND)SendMessageW(list,LVM_GETHEADER,0,0),HDM_GETITEMCOUNT,0,0)==4);
    CHECK(GetDlgItem(state_page,2209)==NULL);
    CHECK(wait_text(mode,L"Caps Lock: No tap pending")&&contains(mode,L"Left Alt: No tap pending"));
    for(int page_index=0;page_index<5;page_index++) {
        CHECK(select_tab(tabs,page_index)&&foreground());CHECK(tap_key(VK_CAPITAL));
        CHECK(select_tab(tabs,2)&&wait_text(mode,L"Current mode: Command"));
        CHECK(select_tab(tabs,page_index)&&foreground());CHECK(tap_key(VK_LMENU));
        CHECK(select_tab(tabs,2)&&wait_text(mode,L"Current mode: Typing"));
    }
    puts("PASS Caps Lock and Left Alt mode taps on every TypingVE page");fflush(stdout);
    CHECK(send_ctrl(1));CHECK(ctrl_row(list,L"Down",L"Down",L"Match"));
    click(2200);CHECK(wait_text(summary,L"Frozen sample"));SendMessageW(summary,WM_GETTEXT,ARRAYSIZE(frozen),(LPARAM)frozen);
    CHECK(send_ctrl(0));SendMessageW(summary,WM_GETTEXT,ARRAYSIZE(later),(LPARAM)later);CHECK(wcscmp(frozen,later)==0);
    CHECK(ctrl_row(list,L"Down",L"Down",L"Match"));
    CHECK(send_ctrl(1));click(2202);CHECK(wait_text(result,L"Reset completed"));CHECK(wait_text(client,L"Enabled"));
    CHECK(SendMessageW(view,CB_GETCOUNT,0,0)==4);SendMessageW(view,CB_SETCURSEL,3,0);PostMessageW(client,WM_COMMAND,MAKEWPARAM(2203,CBN_SELCHANGE),(LPARAM)view);pump(100);
    CHECK(ctrl_row(list,L"Down",L"Down",L"Match"));CHECK(contains(mode,L"Current mode: Typing"));
    SetWindowPos(client,NULL,0,0,1000,780,SWP_NOMOVE|SWP_NOZORDER);pump(100);
    swprintf_s(image,ARRAYSIZE(image),L"%s/keyboard-state-held.bmp",argv[3]);CHECK(capture(image));
    SendMessageW(view,CB_SETCURSEL,0,0);PostMessageW(client,WM_COMMAND,MAKEWPARAM(2203,CBN_SELCHANGE),(LPARAM)view);pump(100);
    PostMessageW(client,WM_COMMAND,1002,0);CHECK(wait_text(client,L"Disabled"));pump(400);
    click(2202);CHECK(wait_text(result,L"Reset completed"));CHECK(contains(client,L"Disabled"));
    CHECK(foreground());pump(300);CHECK(wait_text(mode,L"Caps Lock: Inactive"));CHECK(ctrl_row(list,L"Down",L"Inactive",L"Unknown"));CHECK(send_ctrl(0));
    puts("PASS held-key observation, frozen evidence, reset snapshots, held Control preservation and disabled reset");fflush(stdout);
    /* Live captions show whole seconds and sampling may follow the next second
       boundary by 200 ms. Allow that full interval rather than only 1.1 s. */
    {int focus_lost=0;ULONGLONG until=GetTickCount64()+1500,cpu_start=cpu_time(),cpu_used=0;
        SendMessageW(summary,WM_GETTEXT,ARRAYSIZE(frozen),(LPARAM)frozen);
        while(GetTickCount64()<until){pump(20);if(GetForegroundWindow()!=client)focus_lost=1;}
        cpu_used=cpu_time()-cpu_start;SendMessageW(summary,WM_GETTEXT,ARRAYSIZE(later),(LPARAM)later);
        if(!focus_lost){CHECK(wcscmp(frozen,later)!=0);printf("OBSERVATION active: CPU %.2f ms/1.5s without control polling (sampling capped at 5 Hz)\n",(double)cpu_used/10000.0);}
        else puts("OBSERVATION active CPU measurement unavailable: another window took foreground.");
        SendMessageW(tabs,WM_KEYDOWN,VK_LEFT,0);pump(250);CHECK(SendMessageW(tabs,TCM_GETCURSEL,0,0)==1);CHECK(foreground());
        cpu_start=cpu_time();pump(1100);cpu_used=cpu_time()-cpu_start;
        if(GetForegroundWindow()==client)printf("OBSERVATION existing Event tab: CPU %.2f ms/1.1s\n",(double)cpu_used/10000.0);
        else puts("OBSERVATION existing-tab CPU measurement unavailable: foreground changed.");
        SendMessageW(tabs,WM_KEYDOWN,VK_RIGHT,0);pump(250);CHECK(SendMessageW(tabs,TCM_GETCURSEL,0,0)==2);CHECK(foreground());
        ShowWindow(client,SW_HIDE);pump(250);SendMessageW(summary,WM_GETTEXT,ARRAYSIZE(frozen),(LPARAM)frozen);cpu_start=cpu_time();pump(1100);cpu_used=cpu_time()-cpu_start;
        SendMessageW(summary,WM_GETTEXT,ARRAYSIZE(later),(LPARAM)later);CHECK(wcscmp(frozen,later)==0&&contains(GetDlgItem(state_page,2214),L"View paused"));
        printf("OBSERVATION hidden: zero sample changes/1.1s, CPU %.2f ms without control polling\n",(double)cpu_used/10000.0);
        sampler_cost();
        PostMessageW(client,WM_COMMAND,1004,0);pump(250);CHECK(foreground());}
    SetWindowPos(client,NULL,0,0,1000,780,SWP_NOMOVE|SWP_NOZORDER);pump(150);
    CHECK(block_fits(summary)&&block_fits(mode));
    swprintf_s(image,ARRAYSIZE(image),L"%s/keyboard-state-wide.bmp",argv[3]);CHECK(capture(image));
    {LOGFONTW original_font={0},large_font={0};
    CHECK(GetObjectW((HFONT)SendMessageW(mode,WM_GETFONT,0,0),sizeof(original_font),&original_font)==sizeof(original_font));
    dpi=GetDpiForWindow(client);SetWindowPos(client,NULL,0,0,400,650,SWP_NOMOVE|SWP_NOZORDER);pump(150);
    /* Supply the required suggested RECT for synchronous system marshalling. */
    {RECT suggested={0};CHECK(GetWindowRect(client,&suggested));
    SendMessageW(client,WM_DPICHANGED,MAKELONG(dpi*2,dpi*2),(LPARAM)&suggested);pump(250);}
    CHECK(GetObjectW((HFONT)SendMessageW(mode,WM_GETFONT,0,0),sizeof(large_font),&large_font)==sizeof(large_font));
    printf("OBSERVATION native font before=%ld after=%ld requested DPI=%u\n",original_font.lfHeight,large_font.lfHeight,dpi*2);
    CHECK(labs(large_font.lfHeight)>=labs(original_font.lfHeight)*2-2);}
    CHECK(block_fits(summary)&&block_fits(mode));
    SendMessageW(state_page,WM_VSCROLL,SB_BOTTOM,0);pump(100);
    {RECT block={0},page={0};SCROLLINFO scroll={0};GetWindowRect(mode,&block);GetWindowRect(state_page,&page);
        scroll.cbSize=sizeof(scroll);scroll.fMask=SIF_ALL;CHECK(GetScrollInfo(state_page,SB_VERT,&scroll));
        CHECK(block.bottom<=page.bottom&&scroll.nMax>=block.bottom-page.top+scroll.nPos-1);}
    swprintf_s(image,ARRAYSIZE(image),L"%s/keyboard-state-narrow-large-text.bmp",argv[3]);CHECK(capture(image));
    puts("PASS native text wrapping, narrow scrolling and doubled native font/DPI layout");fflush(stdout);
cleanup:
    if(file)fclose(file);if(control_down)send_ctrl(0);
    if(child_process.hProcess){if(client)PostMessageW(client,WM_COMMAND,1003,0);
        if(WaitForSingleObject(child_process.hProcess,5000)!=WAIT_OBJECT_0){TerminateProcess(child_process.hProcess,99);WaitForSingleObject(child_process.hProcess,5000);failures++;}
        GetExitCodeProcess(child_process.hProcess,&exit_code);CloseHandle(child_process.hThread);CloseHandle(child_process.hProcess);
    }
    return failures?1:(exit_code==0?0:1);
}
