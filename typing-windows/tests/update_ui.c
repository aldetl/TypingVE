#define UNICODE
#define _UNICODE
#include <windows.h>
#include <commctrl.h>
#include <stdio.h>
#include <wchar.h>
#include <string.h>

static DWORD pid;
static HWND client,dialog;
static int failures;
#define CHECK(c) do {if(!(c)){fwprintf(stderr,L"FAIL updates line %d: %S (%lu)\n",__LINE__,#c,GetLastError());failures++;goto cleanup;}}while(0)
static void pump(DWORD milliseconds) {
    ULONGLONG end=GetTickCount64()+milliseconds;
    do {MSG message;while(PeekMessageW(&message,NULL,0,0,PM_REMOVE)){TranslateMessage(&message);DispatchMessageW(&message);}
        MsgWaitForMultipleObjects(0,NULL,FALSE,5,QS_ALLINPUT);
    }while(GetTickCount64()<end);
}
static BOOL CALLBACK find(HWND window,LPARAM unused) {
    DWORD owner=0;wchar_t name[128];(void)unused;GetWindowThreadProcessId(window,&owner);
    if(owner!=pid)return TRUE;GetClassNameW(window,name,ARRAYSIZE(name));
    if(wcscmp(name,L"TypingWindowsClient")==0)client=window;
    if(wcscmp(name,L"TypingUpdateDialog")==0)dialog=window;
    return TRUE;
}
static int write_file(const wchar_t *path,const char *value) {
    FILE *file=NULL;if(_wfopen_s(&file,path,L"wb")||!file)return 0;
    int ok=fputs(value,file)>=0;return fclose(file)==0&&ok;
}
static int fixture(const wchar_t *path,const char *version) {
    char text[2048];sprintf_s(text,sizeof(text),"{\"schema_version\":1,\"releases\":[{\"version\":\"%s\",\"name\":\"TypingVE fixture release\",\"platform\":\"windows\",\"release_date\":\"2026-12-18\",\"page_url\":\"https://xdetail.org/typing/#download\",\"packages\":[{\"architecture\":\"x64\",\"min_os_version\":\"6.1\",\"download_url\":\"https://xdetail.org/downloads/typing/%s/fixture.zip\"},{\"architecture\":\"x86\",\"min_os_version\":\"6.1\",\"download_url\":\"https://xdetail.org/downloads/typing/%s/fixture-x86.zip\"}]}]}",version,version,version);
    return write_file(path,text);
}
static int wait_result(const wchar_t *fragment) {
    ULONGLONG end=GetTickCount64()+5000;wchar_t text[4096];
    do {SendMessageW(GetDlgItem(dialog,3100),WM_GETTEXT,ARRAYSIZE(text),(LPARAM)text);if(wcsstr(text,fragment))return 1;pump(10);}while(GetTickCount64()<end);
    fwprintf(stderr,L"Expected %ls; actual result: %ls\n",fragment,text);return 0;
}
static int open_result(HWND button) {
    dialog=NULL;PostMessageW(button,BM_CLICK,0,0);
    ULONGLONG end=GetTickCount64()+5000;
    do {EnumWindows(find,0);if(dialog&&GetDlgItem(dialog,3100))return 1;pump(10);}while(GetTickCount64()<end);return 0;
}
static int block_fits(HWND block) {
    RECT area;TEXTMETRICW metrics;HDC dc=GetDC(block);HGDIOBJ old=SelectObject(dc,(HFONT)SendMessageW(block,WM_GETFONT,0,0));
    int ok=GetTextMetricsW(dc,&metrics);SelectObject(dc,old);ReleaseDC(block,dc);
    SendMessageW(block,EM_GETRECT,0,(LPARAM)&area);
    return ok&&area.bottom-area.top>=SendMessageW(block,EM_GETLINECOUNT,0,0)*metrics.tmHeight;
}
static int capture(const wchar_t *path) {
    RECT r;GetClientRect(dialog,&r);HDC dc=GetDC(dialog),memory=CreateCompatibleDC(dc);HBITMAP bitmap=CreateCompatibleBitmap(dc,r.right,r.bottom);
    HGDIOBJ old=SelectObject(memory,bitmap);int ok=PrintWindow(dialog,memory,PW_CLIENTONLY);
    BITMAPINFO info={0};info.bmiHeader.biSize=sizeof(BITMAPINFOHEADER);info.bmiHeader.biWidth=r.right;info.bmiHeader.biHeight=r.bottom;
    info.bmiHeader.biPlanes=1;info.bmiHeader.biBitCount=32;info.bmiHeader.biCompression=BI_RGB;
    DWORD bytes=(DWORD)(r.right*r.bottom*4);void *pixels=HeapAlloc(GetProcessHeap(),0,bytes);SelectObject(memory,old);
    if(!pixels)ok=0;else if(!GetDIBits(memory,bitmap,0,(UINT)r.bottom,pixels,&info,DIB_RGB_COLORS))ok=0;
    FILE *file=NULL;if(ok&&_wfopen_s(&file,path,L"wb")==0&&file){BITMAPFILEHEADER header={0};header.bfType=0x4d42;header.bfOffBits=sizeof(header)+sizeof(info.bmiHeader);header.bfSize=header.bfOffBits+bytes;
        ok=fwrite(&header,1,sizeof(header),file)==sizeof(header)&&fwrite(&info.bmiHeader,1,sizeof(info.bmiHeader),file)==sizeof(info.bmiHeader)&&fwrite(pixels,1,bytes,file)==bytes;fclose(file);
    }else ok=0;
    if(pixels)HeapFree(GetProcessHeap(),0,pixels);DeleteObject(bitmap);DeleteDC(memory);ReleaseDC(dialog,dc);return ok;
}
int wmain(int argc,wchar_t **argv) {
    STARTUPINFOW startup={0};PROCESS_INFORMATION process={0};wchar_t config[4096],feed[4096],command[16384],path[4096],preference[4096];
    HWND help=NULL,button=NULL;int chinese=argc==5&&wcscmp(argv[4],L"zh-CN")==0;DWORD code=99;
    int live=argc==6&&wcscmp(argv[5],L"--network")==0;
    int published=argc==6&&wcscmp(argv[5],L"--published")==0;
    if(argc!=5&&!live&&!published)return 2;SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    CHECK(CreateDirectoryW(argv[3],NULL)||GetLastError()==ERROR_ALREADY_EXISTS);
    swprintf_s(config,ARRAYSIZE(config),L"%s/configuration.ini",argv[3]);swprintf_s(feed,ARRAYSIZE(feed),L"%s/feed.json",argv[3]);
    swprintf_s(preference,ARRAYSIZE(preference),L"%s/Typing",argv[3]);CreateDirectoryW(preference,NULL);
    swprintf_s(path,ARRAYSIZE(path),L"%s/language.txt",preference);CHECK(write_file(path,chinese?"zh-CN":"en"));
    CHECK(write_file(config,"[common]\r\nhotkey=Control+Shift+F12\r\n[modekeys]\r\nCapsLock=mode\r\nI=Up\r\n"));
    if(!published){CHECK(fixture(feed,"99.0.0-beta"));}SetEnvironmentVariableW(L"TYPINGVE_TEST_UPDATE_FEED",live?NULL:feed);SetEnvironmentVariableW(L"LOCALAPPDATA",argv[3]);
    swprintf_s(command,ARRAYSIZE(command),L"\"%s\" --inputsim \"%s\" --config \"%s\" --state \"%s/window.txt\" --log \"%s/test.log\"",argv[1],argv[2],config,argv[3],argv[3]);
    startup.cb=sizeof(startup);startup.dwFlags=STARTF_USESHOWWINDOW;startup.wShowWindow=SW_HIDE;
    CHECK(CreateProcessW(argv[1],command,NULL,NULL,FALSE,CREATE_NO_WINDOW,NULL,NULL,&startup,&process));pid=process.dwProcessId;
    for(int i=0;i<500&&!client;i++){EnumWindows(find,0);pump(10);}CHECK(client);
    PostMessageW(client,WM_COMMAND,1004,0);pump(200);
    for(HWND page=FindWindowExW(client,NULL,L"TypingPage",NULL);page;page=FindWindowExW(client,page,L"TypingPage",NULL))if(GetDlgItem(page,2042))help=page;
    CHECK(help);button=GetDlgItem(help,2042);CHECK(button);
    {HWND tabs=GetDlgItem(client,2000);NMHDR notification={0};notification.hwndFrom=tabs;notification.idFrom=2000;notification.code=TCN_SELCHANGE;
        void *remote=VirtualAllocEx(process.hProcess,NULL,sizeof(notification),MEM_COMMIT|MEM_RESERVE,PAGE_READWRITE);SIZE_T copied=0;CHECK(remote);
        CHECK(WriteProcessMemory(process.hProcess,remote,&notification,sizeof(notification),&copied)&&copied==sizeof(notification));
        SendMessageW(tabs,TCM_SETCURSEL,4,0);SendMessageW(client,WM_NOTIFY,2000,(LPARAM)remote);VirtualFreeEx(process.hProcess,remote,0,MEM_RELEASE);pump(100);}
    CHECK(open_result(button));
    if(live||published){ULONGLONG until=GetTickCount64()+12000;wchar_t text[4096]={0};
        do {SendMessageW(GetDlgItem(dialog,3100),WM_GETTEXT,ARRAYSIZE(text),(LPARAM)text);
            if(text[0]&&!wcsstr(text,L"Checking for updates")&&IsWindowEnabled(GetDlgItem(dialog,3101)))break;pump(20);
        }while(GetTickCount64()<until);
        CHECK(text[0]&&!wcsstr(text,L"Checking for updates")&&IsWindowEnabled(GetDlgItem(dialog,3101)));
        if(published){CHECK(wcsstr(text,L"newer than the published")&&wcsstr(text,L"1.5.2"));}
        wprintf(L"PASS %ls check completed: %ls\n",published?L"generated website feed":L"live native HTTP",text);goto cleanup;}
    CHECK(wait_result(L"99.0.0-beta"));CHECK(IsWindowVisible(GetDlgItem(dialog,3102)));CHECK(!IsWindowEnabled(client));CHECK(block_fits(GetDlgItem(dialog,3100)));
    {HWND first=dialog;PostMessageW(client,WM_APP+42,0,0);pump(100);CHECK(GetLastActivePopup(client)==first);}
    swprintf_s(path,ARRAYSIZE(path),L"%s/normal.bmp",argv[3]);CHECK(capture(path));
    SetWindowPos(dialog,NULL,0,0,320,300,SWP_NOMOVE|SWP_NOZORDER);pump(100);CHECK(block_fits(GetDlgItem(dialog,3100)));
    swprintf_s(path,ARRAYSIZE(path),L"%s/narrow.bmp",argv[3]);CHECK(capture(path));
    {LOGFONTW before={0},after={0};RECT suggested;UINT enlarged=384;
        CHECK(GetObjectW((HFONT)SendMessageW(GetDlgItem(dialog,3100),WM_GETFONT,0,0),sizeof(before),&before));
        GetWindowRect(dialog,&suggested);SendMessageW(dialog,WM_DPICHANGED,MAKEWPARAM(enlarged,enlarged),(LPARAM)&suggested);pump(100);
        CHECK(GetObjectW((HFONT)SendMessageW(GetDlgItem(dialog,3100),WM_GETFONT,0,0),sizeof(after),&after));
        wprintf(L"Font reflow: %ld -> %ld at %u test DPI\n",before.lfHeight,after.lfHeight,enlarged);CHECK(after.lfHeight<before.lfHeight);}
    CHECK(block_fits(GetDlgItem(dialog,3100)));
    swprintf_s(path,ARRAYSIZE(path),L"%s/enlarged-top.bmp",argv[3]);CHECK(capture(path));
    PostMessageW(dialog,WM_VSCROLL,SB_BOTTOM,0);pump(100);
    {RECT close,bounds;GetWindowRect(GetDlgItem(dialog,2),&close);MapWindowPoints(NULL,dialog,(POINT*)&close,2);GetClientRect(dialog,&bounds);CHECK(close.top>=0&&close.bottom<=bounds.bottom);}
    swprintf_s(path,ARRAYSIZE(path),L"%s/enlarged.bmp",argv[3]);CHECK(capture(path));
    CHECK(write_file(feed,"invalid JSON"));PostMessageW(GetDlgItem(dialog,3101),BM_CLICK,0,0);CHECK(wait_result(chinese?L"无法检查更新":L"Unable to check for updates"));CHECK(!IsWindowVisible(GetDlgItem(dialog,3102)));
    CHECK(fixture(feed,"1.6.0"));PostMessageW(GetDlgItem(dialog,3101),BM_CLICK,0,0);CHECK(wait_result(chinese?L"最新兼容版本":L"latest compatible version"));
    PostMessageW(dialog,WM_COMMAND,2,0);pump(150);CHECK(!IsWindow(dialog));CHECK(IsWindowEnabled(client));
    CHECK(fixture(feed,"1.5.2"));CHECK(open_result(button));CHECK(wait_result(chinese?L"高于已发布":L"newer than the published"));CHECK(!IsWindowVisible(GetDlgItem(dialog,3102)));
    PostMessageW(dialog,WM_CLOSE,0,0);pump(150);CHECK(open_result(button));PostMessageW(dialog,WM_CLOSE,0,0);pump(150);CHECK(IsWindowEnabled(client));
    CHECK(open_result(button));PostMessageW(client,WM_COMMAND,1003,0);CHECK(WaitForSingleObject(process.hProcess,5000)==WAIT_OBJECT_0);
    CHECK(GetExitCodeProcess(process.hProcess,&code)&&code==0);
    puts("PASS updates: localized native entry/result, beta offer, reflow/enlarged font/scroll, invalid/retry/current/ahead, close/reopen and Quit");
cleanup:
    if(process.hProcess){if(WaitForSingleObject(process.hProcess,0)==WAIT_TIMEOUT){if(dialog)PostMessageW(dialog,WM_CLOSE,0,0);if(client)PostMessageW(client,WM_COMMAND,1003,0);WaitForSingleObject(process.hProcess,5000);}
        CloseHandle(process.hThread);CloseHandle(process.hProcess);}
    return failures?1:0;
}
