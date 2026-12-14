// Test-only C++ client. Use the x64 Windows SDK's unmodified interface
// declarations to check the ABI exposed by our Rust COM server. No registration.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <shlobj.h>
#include <shobjidl.h>
#include <psapi.h>
#include <wrl/client.h>
#include <array>
#include <chrono>
#include <cstdio>
#include <string>
#include <stdexcept>
using Microsoft::WRL::ComPtr;
using Clock = std::chrono::steady_clock;
using Text = std::wstring;
using Cmd = ComPtr<IExplorerCommand>;
using Items = ComPtr<IShellItemArray>;
using GetClass = HRESULT(STDAPICALLTYPE *)(REFCLSID, REFIID, LPVOID *);
using CanUnload = HRESULT(STDAPICALLTYPE *)();

constexpr GUID clsid = {0x01a26da4, 0x848a, 0x7332, {0x96,0x67,0x1a,0x03,0xd6,0x74,0x71,0x2d}};
constexpr const wchar_t* verbs[] = { L"--open", L"--extract", L"--extract-here",
    L"--extract-folder", L"--test", L"--create-zip", L"--create-7z", L"--advanced", L"--convert" };
constexpr const wchar_t* titles[] = { L"Open with Rove", L"Extract files...", L"Extract Here",
    L"Extract to “résumé && docs 東京”", L"Test archive", L"Compress to ZIP",
    L"Compress to 7z", L"Compress to...", L"Convert archive..." };
constexpr int count = sizeof(verbs) / sizeof(verbs[0]);
constexpr const wchar_t* fixture = L"résumé & docs 東京.TAR.Zst";
constexpr int loops = 250;
#define CHECK(test) do { if (!(test)) throw std::runtime_error("Check failed at line " \
    LINE_AS_TEXT(__LINE__) ": " #test); } while (0)
#define STR_BODY(X) #X
#define LINE_AS_TEXT(N) STR_BODY(N)

static Text here() {
    wchar_t dir[32768];
    DWORD n = GetCurrentDirectoryW(32768, dir);
    CHECK(n && n < 32768);
    return Text(dir) + L"\\";
}

static void mark(const Text& path) {
    auto f = CreateFileW(path.c_str(),GENERIC_WRITE,0,nullptr,CREATE_NEW,FILE_ATTRIBUTE_NORMAL,nullptr);
    CHECK(f != INVALID_HANDLE_VALUE);
    CloseHandle(f);
}

static Items selected(const Text& file) {
    ComPtr<IShellItem> item;
    CHECK(S_OK == SHCreateItemFromParsingName(file.c_str(),nullptr,IID_PPV_ARGS(&item)));
    Items array;
    CHECK(S_OK == SHCreateShellItemArrayFromShellItem(item.Get(),IID_PPV_ARGS(&array)));
    return array;
}

static Items multiple(const Text& a,const Text& b) {
    PIDLIST_ABSOLUTE pair[] = { ILCreateFromPathW(a.c_str()), ILCreateFromPathW(b.c_str()) };
    CHECK(pair[0] && pair[1]);
    PCIDLIST_ABSOLUTE items[] = {pair[0],pair[1]};
    Items array;
    auto hr = SHCreateShellItemArrayFromIDLists(2,items,&array);
    ILFree(pair[0]);
    ILFree(pair[1]);
    CHECK(hr == S_OK);
    return array;
}

static Text text(IExplorerCommand* cmd, IShellItemArray* items, bool icon = false) {
    PWSTR value = nullptr;
    CHECK(S_OK == (icon ? cmd->GetIcon(items,&value) : cmd->GetTitle(items,&value)));
    CHECK(value);
    Text result(value);
    CoTaskMemFree(value);
    return result;
}

static void state(IExplorerCommand* cmd,IShellItemArray* arr,EXPCMDSTATE expected) {
    EXPCMDSTATE s{};
    CHECK(cmd->GetState(arr,FALSE,&s) == E_PENDING);
    CHECK(cmd->GetState(arr,TRUE,&s) == S_OK && s == expected);
}

static void icon(IExplorerCommand* cmd,IShellItemArray* arr,HMODULE dll,unsigned id) {
    CHECK(text(cmd,arr,true) == here()+L"RoveShell.dll,-"+std::to_wstring(id));
    auto h = static_cast<HICON>(LoadImageW(dll,MAKEINTRESOURCEW(id),IMAGE_ICON,16,16,LR_DEFAULTCOLOR));
    CHECK(h);
    DestroyIcon(h);
}

static std::array<Cmd,count> enumerate(IExplorerCommand* root) {
    ComPtr<IEnumExplorerCommand> e;
    CHECK(root->EnumSubCommands(&e) == S_OK);
    std::array<Cmd,count> cmds;
    for (auto& cmd : cmds) CHECK(e->Next(1,&cmd,nullptr)==S_OK);
    Cmd tail;
    ULONG got=100;
    CHECK(e->Next(1,&tail,&got)==S_FALSE && !tail && !got);
    return cmds;
}

static void menu(IExplorerCommand* root,IShellItemArray* arr) {
    state(root,arr,ECS_ENABLED);
    CHECK(text(root,arr) == L"Rove");
    CHECK(!text(root,arr,true).empty());
    auto commands = enumerate(root);
    for (int i=0;i<count;i++) {
        auto cmd=commands[i].Get();
        state(cmd,arr,ECS_ENABLED);
        CHECK(text(cmd,arr) == titles[i]);
        CHECK(!text(cmd,arr,true).empty());
    }
}

static void extra_checks(IExplorerCommand* root,IShellItemArray* arr,HMODULE dll) {
    auto plain=selected(here()+L"plain.txt");
    auto folder=selected(here()+L"Directory");
    auto disguised=selected(here()+L"folder.zip");
    auto many=multiple(here()+L"plain.txt",here()+fixture);
    auto zip=selected(here()+L"real.zip");
    EXPCMDFLAGS flags{};
    ComPtr<IUnknown> identity;
    ComPtr<IExplorerCommand> again;
    ComPtr<IClassFactory> invalid;
    CHECK(root->QueryInterface(IID_PPV_ARGS(&identity))==S_OK);
    CHECK(identity.As(&again)==S_OK && again.Get()==root);
    CHECK(identity.As(&invalid)==E_NOINTERFACE && !invalid);
    CHECK(root->GetFlags(&flags)==S_OK && flags==ECF_HASSUBCOMMANDS);
    CHECK(root->Invoke(arr,nullptr)==E_NOTIMPL);
    CHECK(root->GetTitle(arr,nullptr)==E_POINTER);
    CHECK(root->GetFlags(nullptr)==E_POINTER);
    CHECK(root->GetCanonicalName(nullptr)==E_POINTER);
    CHECK(root->GetState(arr,FALSE,nullptr)==E_POINTER);
    CHECK(root->GetIcon(arr,nullptr)==E_POINTER);
    PWSTR tip=nullptr;
    CHECK(root->GetToolTip(arr,&tip)==E_NOTIMPL && !tip);
    CHECK(root->EnumSubCommands(nullptr)==E_POINTER);
    state(root,plain.Get(),ECS_ENABLED);
    state(root,folder.Get(),ECS_ENABLED);
    state(root,many.Get(),ECS_ENABLED);
    state(root,nullptr,ECS_HIDDEN);
    icon(root,arr,dll,100);
    GUID ids[count+1];
    CHECK(root->GetCanonicalName(&ids[0])==S_OK && ids[0]==clsid);
    ComPtr<IEnumExplorerCommand> it,copy,qi;
    CHECK(root->EnumSubCommands(&it)==S_OK);
    CHECK(it.As(&qi)==S_OK);
    CHECK(it->Clone(nullptr)==E_POINTER);
    CHECK(it->Next(1,nullptr,nullptr)==E_POINTER);
    CHECK(it->Skip(3)==S_OK && it->Clone(&copy)==S_OK && it->Reset()==S_OK);
    Cmd named;
    CHECK(copy->Next(1,&named,nullptr)==S_OK && text(named.Get(),arr)==titles[3]);
    CHECK(copy->Skip(ULONG_MAX)==S_FALSE);
    IExplorerCommand* cmds[count+1]={};
    ULONG got=100;
    CHECK(it->Next(count+1,cmds,&got)==S_FALSE && got==count);
    for (int i=0;i<count;i++) {
        auto cmd=cmds[i];
        const bool archive = i < 5 || i == count - 1;
        CHECK(cmd->GetFlags(&flags)==S_OK && flags==ECF_DEFAULT);
        CHECK(cmd->GetCanonicalName(&ids[i+1])==S_OK);
        for (int j=0;j<=i;j++) CHECK(ids[i+1]!=ids[j]);
        icon(cmd,arr,dll,101+i);
        CHECK(text(cmd,arr)==titles[i]);
        state(cmd,zip.Get(),ECS_ENABLED);
        state(cmd,plain.Get(),archive ? ECS_HIDDEN : ECS_ENABLED);
        state(cmd,folder.Get(),archive ? ECS_HIDDEN : ECS_ENABLED);
        state(cmd,disguised.Get(),archive ? ECS_HIDDEN : ECS_ENABLED);
        state(cmd,many.Get(),archive ? ECS_HIDDEN : ECS_ENABLED);
        state(cmd,nullptr,ECS_HIDDEN);
        if (archive) CHECK(cmd->Invoke(many.Get(),nullptr)==E_INVALIDARG);
        if (archive) CHECK(cmd->Invoke(plain.Get(),nullptr)==E_INVALIDARG);
        if (archive) CHECK(cmd->Invoke(disguised.Get(),nullptr)==E_INVALIDARG);
        ComPtr<IEnumExplorerCommand> none;
        CHECK(cmd->EnumSubCommands(&none)==E_NOTIMPL && !none);
        cmd->Release();
    }
}

// This test directory contains a separate copy of this host named
// rove-desktop.exe. The copy checks its own argv and writes a completion
// marker. No real GUI, archive handler, command line shell or data is opened.
static void dispatch(IExplorerCommand* root,IShellItemArray* items) {
    auto commands=enumerate(root);
    for (int i=0;i<count;i++) {
        auto path=here()+L"passed"+verbs[i];
        CHECK(GetFileAttributesW(path.c_str())==INVALID_FILE_ATTRIBUTES);
        CHECK(commands[i]->Invoke(items,nullptr)==S_OK);
        const auto end=Clock::now()+std::chrono::seconds(10);
        while(GetFileAttributesW(path.c_str())==INVALID_FILE_ATTRIBUTES) {
            CHECK(Clock::now()<end);
            Sleep(10);
        }
    }
}

static PROCESS_MEMORY_COUNTERS_EX counters() {
    PROCESS_MEMORY_COUNTERS_EX memory{};
    memory.cb=sizeof(memory);
    CHECK(GetProcessMemoryInfo(GetCurrentProcess(),reinterpret_cast<PROCESS_MEMORY_COUNTERS*>(&memory),sizeof(memory)));
    return memory;
}

static long long cpu100ns() {
    FILETIME creation,exit,kernel,user;
    CHECK(GetProcessTimes(GetCurrentProcess(),&creation,&exit,&kernel,&user));
    return (static_cast<long long>(kernel.dwHighDateTime)+user.dwHighDateTime)*(1LL<<32)
        +kernel.dwLowDateTime+user.dwLowDateTime;
}

static void exercise(bool run_dispatch) {
    auto selection=selected(here()+fixture);
    // Prime the SDK's item path lookup before the baseline sample.
    ComPtr<IShellItem> warmup;
    PWSTR path{};
    CHECK(selection->GetItemAt(0,&warmup)==S_OK);
    CHECK(warmup->GetDisplayName(SIGDN_FILESYSPATH,&path)==S_OK);
    CoTaskMemFree(path);
    const auto dllpath=here()+L"RoveShell.dll";
    const auto before=counters();
    const auto start=Clock::now();
    HMODULE dll=LoadLibraryExW(dllpath.c_str(),nullptr,
        LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR|LOAD_LIBRARY_SEARCH_SYSTEM32);
    CHECK(dll);
    const auto loaded=counters();
    auto create=reinterpret_cast<GetClass>(GetProcAddress(dll,"DllGetClassObject"));
    auto unload=reinterpret_cast<CanUnload>(GetProcAddress(dll,"DllCanUnloadNow"));
    CHECK(create && unload && unload()==S_OK);
    ComPtr<IClassFactory> factory;
    CHECK(create(clsid,IID_IClassFactory,nullptr)==E_POINTER);
    CHECK(create(GUID_NULL,IID_PPV_ARGS(&factory))==CLASS_E_CLASSNOTAVAILABLE);
    CHECK(create(clsid,IID_PPV_ARGS(&factory))==S_OK);
    CHECK(unload()==S_FALSE);
    Cmd root;
    CHECK(factory->CreateInstance(factory.Get(),IID_PPV_ARGS(&root))==CLASS_E_NOAGGREGATION);
    CHECK(factory->CreateInstance(nullptr,IID_PPV_ARGS(&root))==S_OK);
    menu(root.Get(),selection.Get());
    const auto ready=Clock::now();
    const auto first=counters();
    const auto before_loop=cpu100ns();
    const auto loop=Clock::now();
    for (int n=0;n<loops;n++) menu(root.Get(),selection.Get());
    const auto end=Clock::now();
    const auto after_loop=cpu100ns();
    const auto after=counters();
    extra_checks(root.Get(),selection.Get(),dll);
    if (run_dispatch) dispatch(root.Get(),selection.Get());
    CHECK(factory->LockServer(TRUE)==S_OK);
    factory.Reset();
    CHECK(unload()==S_FALSE);
    root.Reset();
    CHECK(unload()==S_FALSE);
    CHECK(create(clsid,IID_PPV_ARGS(&factory))==S_OK);
    CHECK(factory->LockServer(FALSE)==S_OK);
    factory.Reset();
    CHECK(unload()==S_OK);
    CHECK(FreeLibrary(dll));
    auto micros=[](auto d){return std::chrono::duration<double,std::micro>(d).count();};
    std::printf("{\"menus\":%d,\"loadAndFirstMenuUs\":%.3f,\"meanMenuUs\":%.3f,"
        "\"cpuMsForLoop\":%.4f,\"baseWorkingSet\":%zu,\"firstWorkingSet\":%zu,"
        "\"afterWorkingSet\":%zu,\"peakHostWorkingSet\":%zu,\"basePrivate\":%zu,"
        "\"firstPrivate\":%zu,\"afterPrivate\":%zu,\"peakHostCommit\":%zu,\"dispatches\":%d,"
        "\"loadedWorkingSet\":%zu,\"loadedPrivate\":%zu}\n",
        loops,micros(ready-start),micros(end-loop)/loops,(after_loop-before_loop)/10000.0,
        before.WorkingSetSize,first.WorkingSetSize,after.WorkingSetSize,after.PeakWorkingSetSize,
        before.PrivateUsage,first.PrivateUsage,after.PrivateUsage,after.PeakPagefileUsage,
        run_dispatch?count:0,loaded.WorkingSetSize,loaded.PrivateUsage);
}

int wmain(int argc,wchar_t** argv) {
    try {
        CHECK(GetFileAttributesW(L"isolated-test")!=INVALID_FILE_ATTRIBUTES);
        if (argc==3) {
            CHECK(Text(argv[2])==here()+fixture);
            for (auto v:verbs) if (Text(argv[1])==v) {mark(here()+L"passed"+v);return 0;}
            return 2;
        }
        CHECK(argc==2 && (Text(argv[1])==L"dispatch" || Text(argv[1])==L"measure"));
        CHECK(SUCCEEDED(CoInitializeEx(nullptr,COINIT_APARTMENTTHREADED)));
        exercise(Text(argv[1])==L"dispatch");
        CoUninitialize();
        return 0;
    } catch (const std::exception& err) {
        std::fprintf(stderr,"%s\n",err.what());
        return 1;
    }
}
