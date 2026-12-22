#define UNICODE
#define _UNICODE
#include <windows.h>
#include <commctrl.h>
#include <stdio.h>
#include <wchar.h>
#include <string.h>

static HWND client;
static DWORD pid;
static int failures;
#define CHECK(c) do { if(!(c)){fwprintf(stderr,L"FAIL settings line %d: %S (%lu)\n",__LINE__,#c,GetLastError());failures++;goto cleanup;} }while(0)
static void pump(DWORD duration) {
    ULONGLONG end=GetTickCount64()+duration;
    do { MSG msg;while(PeekMessageW(&msg,NULL,0,0,PM_REMOVE)){TranslateMessage(&msg);DispatchMessageW(&msg);}
        MsgWaitForMultipleObjects(0,NULL,FALSE,5,QS_ALLINPUT);
    }while(GetTickCount64()<end);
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
static BOOL CALLBACK find(HWND window,LPARAM unused) {
    DWORD owner=0;wchar_t name[128];(void)unused;GetWindowThreadProcessId(window,&owner);GetClassNameW(window,name,128);
    if(owner==pid&&wcscmp(name,L"TypingWindowsClient")==0)client=window;return TRUE;
}
static HWND page(void) {
    HWND window=NULL;while((window=FindWindowExW(client,window,L"TypingPage",NULL))!=NULL){if(GetDlgItem(window,2030))return window;}return NULL;
}
static int text_is(HWND window,const wchar_t *value) {
    wchar_t text[2048];SendMessageW(window,WM_GETTEXT,ARRAYSIZE(text),(LPARAM)text);return wcscmp(text,value)==0;
}
static void click(HWND window) { PostMessageW(GetParent(window),WM_COMMAND,MAKEWPARAM(GetDlgCtrlID(window),BN_CLICKED),(LPARAM)window);pump(150); }
static int write_file(const wchar_t *path,const char *value) {
    FILE *f=NULL;if(_wfopen_s(&f,path,L"wb")||!f)return 0;int ok=fputs(value,f)>=0;return fclose(f)==0&&ok;
}
static int read_file(const wchar_t *path,char *value,size_t capacity) {
    FILE *f=NULL;if(_wfopen_s(&f,path,L"rb")||!f)return 0;size_t size=fread(value,1,capacity-1,f);value[size]=0;fclose(f);return 1;
}
static void record(HWND button,UINT key) {
    SetForegroundWindow(client);click(button);
    PostMessageW(button,WM_KEYDOWN,VK_CONTROL,1|(0x1d<<16));
    PostMessageW(button,WM_KEYDOWN,key,1);
    PostMessageW(button,WM_KEYUP,key,(LPARAM)0xc0000001);
    PostMessageW(button,WM_KEYUP,VK_CONTROL,(LPARAM)0xc01d0001);
    pump(200);
}
static int block_fits(HWND window) {
    if(SendMessageW(window,WM_GETTEXTLENGTH,0,0)==0)return 1;
    RECT rect;TEXTMETRICW tm;HDC dc=GetDC(window);HFONT font=(HFONT)SendMessageW(window,WM_GETFONT,0,0);
    HGDIOBJ old=SelectObject(dc,font);int ok=GetTextMetricsW(dc,&tm);SelectObject(dc,old);ReleaseDC(window,dc);
    SendMessageW(window,EM_GETRECT,0,(LPARAM)&rect);
    return ok&&rect.bottom-rect.top>=SendMessageW(window,EM_GETLINECOUNT,0,0)*tm.tmHeight;
}
static int capture(const wchar_t *path) {
    RECT r;GetClientRect(client,&r);HDC dc=GetDC(client),memory=CreateCompatibleDC(dc);HBITMAP bitmap=CreateCompatibleBitmap(dc,r.right,r.bottom);
    HGDIOBJ old=SelectObject(memory,bitmap);int ok=PrintWindow(client,memory,PW_CLIENTONLY);
    BITMAPINFO info={0};info.bmiHeader.biSize=sizeof(BITMAPINFOHEADER);info.bmiHeader.biWidth=r.right;info.bmiHeader.biHeight=r.bottom;
    info.bmiHeader.biPlanes=1;info.bmiHeader.biBitCount=32;info.bmiHeader.biCompression=BI_RGB;
    DWORD bytes=(DWORD)(r.right*r.bottom*4);void *pixels=HeapAlloc(GetProcessHeap(),0,bytes);SelectObject(memory,old);
    if(!pixels)ok=0;else if(!GetDIBits(memory,bitmap,0,(UINT)r.bottom,pixels,&info,DIB_RGB_COLORS))ok=0;
    FILE *f=NULL;if(ok&&_wfopen_s(&f,path,L"wb")==0&&f){BITMAPFILEHEADER header={0};header.bfType=0x4d42;header.bfOffBits=sizeof(header)+sizeof(info.bmiHeader);header.bfSize=header.bfOffBits+bytes;
        ok=fwrite(&header,1,sizeof(header),f)==sizeof(header)&&fwrite(&info.bmiHeader,1,sizeof(info.bmiHeader),f)==sizeof(info.bmiHeader)&&fwrite(pixels,1,bytes,f)==bytes;fclose(f);
    }else ok=0;
    if(pixels)HeapFree(GetProcessHeap(),0,pixels);DeleteObject(bitmap);DeleteDC(memory);ReleaseDC(client,dc);return ok;
}
int wmain(int argc,wchar_t **argv) {
    STARTUPINFOW si={0};PROCESS_INFORMATION pi={0};wchar_t config[4096],command[16384],bitmap[4096];HWND settings=NULL;
    char source[16384],saved[16384];DWORD exit_code=99;int registered=0;
    if(argc!=4)return 2;
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    swprintf_s(config,ARRAYSIZE(config),L"%s/configuration.ini",argv[3]);
    CHECK(write_file(config,"\xef\xbb\xbf; retained\r\n[common]\r\nhotkey=Control+Shift+F12\r\nmode_auto_exit=on\r\nmode_auto_exit_time=5\r\nmode_cursor_tip=on\r\n[modekeys]\r\nCapsLock=mode\r\nI=Up\r\n"));
    swprintf_s(command,ARRAYSIZE(command),L"\"%s\" --inputsim \"%s\" --config \"%s\" --log \"%s/test.log\" --state \"%s/window.txt\"",argv[1],argv[2],config,argv[3],argv[3]);
    si.cb=sizeof(si);si.dwFlags=STARTF_USESHOWWINDOW;si.wShowWindow=SW_HIDE;
    CHECK(CreateProcessW(argv[1],command,NULL,NULL,FALSE,0,NULL,NULL,&si,&pi));pid=pi.dwProcessId;
    for(int i=0;i<100&&!client;i++){EnumWindows(find,0);pump(50);}CHECK(client);
    PostMessageW(client,WM_COMMAND,1004,0);pump(300);SetForegroundWindow(client);pump(100);
    HWND tabs=GetDlgItem(client,2000);CHECK(tabs);for(int tab_index=0;tab_index<3;tab_index++)SendMessageW(tabs,WM_KEYDOWN,VK_RIGHT,0);pump(100);
    settings=page();CHECK(settings&&IsWindowVisible(settings));
    for(int id=2030;id<=2041;id++)CHECK(GetDlgItem(settings,id));
    {RECT language,start,shortcut;GetWindowRect(GetDlgItem(settings,2020),&language);GetWindowRect(GetDlgItem(settings,2019),&start);GetWindowRect(GetDlgItem(settings,2036),&shortcut);CHECK(language.bottom<=start.top&&start.bottom<=shortcut.top);}
    CHECK(SendMessageW(GetDlgItem(settings,2032),BM_GETCHECK,0,0)==BST_CHECKED);
    SendMessageW(GetDlgItem(settings,2033),WM_SETTEXT,0,(LPARAM)L"17");PostMessageW(settings,WM_COMMAND,MAKEWPARAM(2033,EN_KILLFOCUS),(LPARAM)GetDlgItem(settings,2033));pump(150);
    CHECK(read_file(config,source,sizeof(source))&&strstr(source,"mode_auto_exit_time=17\r\n"));
    CHECK(strstr(source,"; retained\r\n")&&strstr(source,"[modekeys]\r\nCapsLock=mode\r\nI=Up\r\n"));
    {HWND spin=GetDlgItem(settings,2034);PostMessageW(spin,WM_LBUTTONDOWN,MK_LBUTTON,MAKELPARAM(10,5));PostMessageW(spin,WM_LBUTTONUP,0,MAKELPARAM(10,5));pump(100);CHECK(text_is(GetDlgItem(settings,2033),L"18"));}
    SendMessageW(GetDlgItem(settings,2033),WM_SETTEXT,0,(LPARAM)L"17");PostMessageW(settings,WM_COMMAND,MAKEWPARAM(2033,EN_KILLFOCUS),(LPARAM)GetDlgItem(settings,2033));pump(100);
    SendMessageW(GetDlgItem(settings,2033),WM_SETTEXT,0,(LPARAM)L"invalid");PostMessageW(settings,WM_COMMAND,MAKEWPARAM(2033,EN_KILLFOCUS),(LPARAM)GetDlgItem(settings,2033));pump(100);
    CHECK(text_is(GetDlgItem(settings,2033),L"17")&&!text_is(GetDlgItem(settings,2039),L""));
    click(GetDlgItem(settings,2032));CHECK(!IsWindowEnabled(GetDlgItem(settings,2033))&&!IsWindowEnabled(GetDlgItem(settings,2034)));
    click(GetDlgItem(settings,2032));CHECK(IsWindowEnabled(GetDlgItem(settings,2033)));
    click(GetDlgItem(settings,2035));CHECK(SendMessageW(GetDlgItem(settings,2035),BM_GETCHECK,0,0)==BST_UNCHECKED);
    CHECK(read_file(config,saved,sizeof(saved)));strcpy_s(source,sizeof(source),saved);strcat_s(source,sizeof(source),"; external edit\r\n");CHECK(write_file(config,source));
    click(GetDlgItem(settings,2035));CHECK(SendMessageW(GetDlgItem(settings,2035),BM_GETCHECK,0,0)==BST_UNCHECKED);CHECK(!text_is(GetDlgItem(settings,2040),L""));CHECK(write_file(config,saved));
    click(GetDlgItem(settings,2035));CHECK(SendMessageW(GetDlgItem(settings,2035),BM_GETCHECK,0,0)==BST_CHECKED);
    puts("PASS immediate timeout/indicator saves, invalid input, disable state, source preservation and conflict rollback");
    PostMessageW(client,WM_COMMAND,1002,0);pump(200);SetForegroundWindow(client);pump(50);
    if(!foreground()){puts("SKIP recording and physical shortcut dispatch: fixture could not acquire foreground focus");goto clear_shortcut;}
    record(GetDlgItem(settings,2030),'J');
    if(!text_is(GetDlgItem(settings,2037),L"Control+J")){wchar_t value[2048],error[2048];SendMessageW(GetDlgItem(settings,2037),WM_GETTEXT,2048,(LPARAM)value);SendMessageW(GetDlgItem(settings,2038),WM_GETTEXT,2048,(LPARAM)error);fwprintf(stderr,L"record value=%s error=%s foreground=%p client=%p\n",value,error,(void*)GetForegroundWindow(),(void*)client);}
    CHECK(text_is(GetDlgItem(settings,2037),L"Control+J"));CHECK(read_file(config,saved,sizeof(saved))&&strstr(saved,"hotkey=Control+J"));
    {INPUT input[4]={0};for(int i=0;i<4;i++)input[i].type=INPUT_KEYBOARD;
        input[0].ki.wVk=VK_CONTROL;input[1].ki.wVk='J';input[2].ki.wVk='J';input[2].ki.dwFlags=KEYEVENTF_KEYUP;input[3].ki.wVk=VK_CONTROL;input[3].ki.dwFlags=KEYEVENTF_KEYUP;
        click(GetDlgItem(settings,2030));CHECK(text_is(GetDlgItem(settings,2030),L"Cancel"));
        CHECK(GetForegroundWindow()==client);CHECK(SendInput(4,input,sizeof(INPUT))==4);pump(300);wchar_t title[512];GetWindowTextW(client,title,ARRAYSIZE(title));CHECK(wcsstr(title,L"Enabled"));
        CHECK(text_is(GetDlgItem(settings,2030),L"Record…"));
        click(GetDlgItem(settings,2030));CHECK(text_is(GetDlgItem(settings,2030),L"Cancel"));
        CHECK(SendInput(4,input,sizeof(INPUT))==4);pump(300);GetWindowTextW(client,title,ARRAYSIZE(title));CHECK(wcsstr(title,L"Disabled"));
        CHECK(text_is(GetDlgItem(settings,2030),L"Record…"));
    }
    registered=RegisterHotKey(NULL,77,MOD_CONTROL|MOD_NOREPEAT,'K');CHECK(registered);
    record(GetDlgItem(settings,2030),'K');CHECK(text_is(GetDlgItem(settings,2037),L"Control+J")&&!text_is(GetDlgItem(settings,2038),L""));
    UnregisterHotKey(NULL,77);registered=0;
    CHECK(SetFileAttributesW(config,FILE_ATTRIBUTE_READONLY));record(GetDlgItem(settings,2030),'K');CHECK(text_is(GetDlgItem(settings,2037),L"Control+J"));CHECK(!text_is(GetDlgItem(settings,2038),L""));CHECK(SetFileAttributesW(config,FILE_ATTRIBUTE_NORMAL));
    registered=RegisterHotKey(NULL,77,MOD_CONTROL|MOD_NOREPEAT,'K');CHECK(registered);CHECK(UnregisterHotKey(NULL,77));registered=0;
    puts("PASS failed save releases candidate native reservation");
    click(GetDlgItem(settings,2030));PostMessageW(GetDlgItem(settings,2030),WM_KEYDOWN,VK_ESCAPE,0);pump(100);CHECK(text_is(GetDlgItem(settings,2037),L"Control+J"));
    puts("PASS local recording, persistence, registration conflict rollback and Escape");
clear_shortcut:
    CHECK(SetFileAttributesW(config,FILE_ATTRIBUTE_READONLY));click(GetDlgItem(settings,2031));
    CHECK(SendMessageW(GetDlgItem(settings,2038),WM_GETTEXTLENGTH,0,0)>0);CHECK(IsWindowEnabled(GetDlgItem(settings,2031)));
    for(int language=0;language<2;language++) {
        HWND combo=GetDlgItem(settings,2020);CHECK(SendMessageW(combo,CB_GETCOUNT,0,0)>=3);SendMessageW(combo,CB_SETCURSEL,language+1,0);SendMessageW(client,WM_APP+85,0,0);pump(100);
        CHECK(text_is(GetDlgItem(settings,2036),language==0?L"Enable/disable shortcut:":L"启用/禁用快捷键："));
        for(int size=0;size<3;size++) {
            int dpi=size==2?192:96;
            SetWindowPos(client,NULL,0,0,size==1?360:800,650,SWP_NOMOVE|SWP_NOZORDER);pump(50);
            RECT dpi_bounds;CHECK(GetWindowRect(client,&dpi_bounds));SendMessageW(client,WM_DPICHANGED,MAKELONG(dpi,dpi),(LPARAM)&dpi_bounds);pump(100);
            CHECK(SendMessageW(GetDlgItem(settings,2038),WM_GETTEXTLENGTH,0,0)>0);CHECK(IsWindowVisible(GetDlgItem(settings,2038)));
            {LOGFONTW lf={0};CHECK(GetObjectW((HFONT)SendMessageW(GetDlgItem(settings,2037),WM_GETFONT,0,0),sizeof(lf),&lf)==sizeof(lf));printf("layout language=%d size=%d font=%ld\n",language,size,lf.lfHeight);}CHECK(block_fits(GetDlgItem(settings,2037)));CHECK(block_fits(GetDlgItem(settings,2038)));CHECK(block_fits(GetDlgItem(settings,2039)));CHECK(block_fits(GetDlgItem(settings,2040)));
            swprintf_s(bitmap,ARRAYSIZE(bitmap),L"%s/settings-%d-%d.bmp",argv[3],language,size);CHECK(capture(bitmap));
            SendMessageW(settings,WM_VSCROLL,SB_BOTTOM,0);pump(50);RECT last,view;GetWindowRect(GetDlgItem(settings,2035),&last);GetClientRect(settings,&view);MapWindowPoints(settings,NULL,(POINT*)&view,2);if(last.bottom>view.bottom){SCROLLINFO si2={0};si2.cbSize=sizeof(si2);si2.fMask=SIF_ALL;GetScrollInfo(settings,SB_VERT,&si2);fprintf(stderr,"layout language=%d size=%d last=%ld view=%ld pos=%d max=%d page=%u\n",language,size,last.bottom,view.bottom,si2.nPos,si2.nMax,si2.nPage);}CHECK(last.bottom<=view.bottom);swprintf_s(bitmap,ARRAYSIZE(bitmap),L"%s/settings-%d-%d-bottom.bmp",argv[3],language,size);CHECK(capture(bitmap));SendMessageW(settings,WM_VSCROLL,SB_TOP,0);
        }
    }
    puts("PASS bilingual normal/narrow/enlarged layout, wrapped actual save errors and scrolling");
    CHECK(SetFileAttributesW(config,FILE_ATTRIBUTE_NORMAL));
    {HWND combo=GetDlgItem(settings,2020);SendMessageW(combo,CB_SETCURSEL,1,0);SendMessageW(client,WM_APP+85,0,0);pump(100);}
    click(GetDlgItem(settings,2031));CHECK(!IsWindowEnabled(GetDlgItem(settings,2031)));CHECK(read_file(config,source,sizeof(source))&&!strstr(source,"hotkey="));
    for(int id=0;id<32;id++)PostMessageW(client,WM_HOTKEY,(WPARAM)id,MAKELPARAM(MOD_CONTROL,'J'));
    PostMessageW(client,WM_HOTKEY,1,0);PostMessageW(client,WM_APP+6,0,0);pump(250);
    {wchar_t title[512];GetWindowTextW(client,title,ARRAYSIZE(title));CHECK(wcsstr(title,L"Disabled"));}
    puts("PASS Clear and stale-message rejection");
    SetForegroundWindow(client);pump(100);
    if(foreground()) {
        record(GetDlgItem(settings,2030),'J');
        CHECK(text_is(GetDlgItem(settings,2037),L"Control+J"));
        CHECK(read_file(config,saved,sizeof(saved))&&strstr(saved,"hotkey=Control+J"));
        INPUT input[4]={0};for(int i=0;i<4;i++)input[i].type=INPUT_KEYBOARD;
        input[0].ki.wVk=VK_CONTROL;input[1].ki.wVk='J';input[2].ki.wVk='J';input[2].ki.dwFlags=KEYEVENTF_KEYUP;input[3].ki.wVk=VK_CONTROL;input[3].ki.dwFlags=KEYEVENTF_KEYUP;
        CHECK(GetForegroundWindow()==client);CHECK(SendInput(4,input,sizeof(INPUT))==4);pump(300);
        wchar_t title[512];GetWindowTextW(client,title,ARRAYSIZE(title));CHECK(wcsstr(title,L"Enabled"));
        CHECK(SendInput(4,input,sizeof(INPUT))==4);pump(300);GetWindowTextW(client,title,ARRAYSIZE(title));CHECK(wcsstr(title,L"Disabled"));
        click(GetDlgItem(settings,2030));click(GetDlgItem(settings,2031));
        CHECK(!IsWindowEnabled(GetDlgItem(settings,2031)));CHECK(text_is(GetDlgItem(settings,2030),L"Record…"));
        puts("PASS Clear-to-record while disabled retains native shortcut, physically toggles both ways and Clear cancels recording");
    } else puts("SKIP physical Clear-to-record regression: fixture could not acquire foreground focus");

cleanup:
    SetFileAttributesW(config,FILE_ATTRIBUTE_NORMAL);
    if(registered)UnregisterHotKey(NULL,77);
    if(client)PostMessageW(client,WM_COMMAND,1003,0);
    if(pi.hProcess){if(WaitForSingleObject(pi.hProcess,5000)!=WAIT_OBJECT_0)failures++;GetExitCodeProcess(pi.hProcess,&exit_code);if(exit_code!=0)failures++;CloseHandle(pi.hProcess);CloseHandle(pi.hThread);}
    puts(failures?"FAIL Windows Settings":"PASS Windows Settings");return failures?1:0;
}
