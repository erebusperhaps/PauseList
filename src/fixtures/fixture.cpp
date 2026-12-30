#include <windows.h>
#include <string>
bool ignore=false;
LRESULT CALLBACK procedure(HWND h,UINT m,WPARAM w,LPARAM l){
if(m==WM_CLOSE&&ignore){ShowWindow(h,SW_HIDE);return 0;}
if(m==WM_DESTROY)PostQuitMessage(0);return DefWindowProc(h,m,w,l);}
int WINAPI WinMain(HINSTANCE h,HINSTANCE,LPSTR,int){
char path[MAX_PATH];GetModuleFileName(NULL,path,MAX_PATH);
std::string name=path;
bool hidden=name.find("Hidden22")!=std::string::npos;
ignore=name.find("Tray22")!=std::string::npos;
WNDCLASS c={};c.hInstance=h;c.lpszClassName="Fixture22";c.lpfnWndProc=procedure;RegisterClass(&c);
if(name.find("NoWindow22")==std::string::npos)CreateWindow("Fixture22","PauseList test",WS_OVERLAPPEDWINDOW|(hidden?0:WS_VISIBLE),0,0,160,80,0,0,h,0);
auto timer=SetTimer(0,0,30000,0);MSG m;while(GetMessage(&m,0,0,0)>0){if(m.message==WM_TIMER&&m.wParam==timer)break;DispatchMessage(&m);}return 0;}
