#include "windows.hpp"

#include <shlobj.h>
#include <shlwapi.h>
#include <msi.h>
#include <algorithm>
#include <memory>

namespace shelf {
namespace {

constexpr DWORD max_settings_bytes = 5 * 1024 * 1024;
constexpr wchar_t apps_folder[] = L"shell:AppsFolder\\";

template <class T>
struct ReleaseCOM { void operator()(T* object) const { object->Release(); } };
template <class T>
using COMPtr = std::unique_ptr<T, ReleaseCOM<T>>;
struct FreeCOM { void operator()(void* data) const { CoTaskMemFree(data); } };

std::wstring shell_name(IShellItem* item, SIGDN format) {
    PWSTR result = nullptr;
    if (FAILED(item->GetDisplayName(format, &result)) || !result)
        return {};
    const std::unique_ptr<wchar_t, FreeCOM> storage(result);
    return result;
}

std::wstring parsing_path(const App& app) {
    return app.target == Target::shell ? apps_folder + app.location : app.location;
}

bool local_entry(const std::wstring& path, bool directory = false) {
    if (!local_path(path))
        return false;
    const UINT drive = GetDriveTypeW(path.substr(0, 3).c_str());
    if (drive != DRIVE_FIXED && drive != DRIVE_REMOVABLE && drive != DRIVE_CDROM && drive != DRIVE_RAMDISK)
        return false;
    for (std::size_t end = path.find(L'\\', 3); end != path.npos; end = path.find(L'\\', end + 1)) {
        const DWORD attributes = GetFileAttributesW(path.substr(0, end).c_str());
        if (attributes == INVALID_FILE_ATTRIBUTES || (attributes & FILE_ATTRIBUTE_REPARSE_POINT) ||
            !(attributes & FILE_ATTRIBUTE_DIRECTORY))
            return false;
    }
    const DWORD attributes = GetFileAttributesW(path.c_str());
    return attributes != INVALID_FILE_ATTRIBUTES && !(attributes & FILE_ATTRIBUTE_REPARSE_POINT) &&
        static_cast<bool>(attributes & FILE_ATTRIBUTE_DIRECTORY) == directory;
}

bool has_suffix(const std::wstring& path, const wchar_t* suffix) {
    return path.size() >= 4 && CompareStringOrdinal(path.data() + path.size() - 4, 4, suffix, 4, TRUE) == CSTR_EQUAL;
}

std::wstring working_folder(const std::wstring& path) {
    const auto slash = path.find_last_of(L'\\');
    return path.substr(0, slash == 2 ? 3 : slash);
}

struct LocalProgram {
    std::wstring path, arguments, working_dir;
    int show = SW_SHOWNORMAL;
};

LocalProgram local_program(const std::wstring& location) {
    if (!launch_target({L"", location, Target::file}) || !local_entry(location))
        return {};
    if (has_suffix(location, L".exe"))
        return {location, {}, working_folder(location)};

    IShellLinkW* shell_link = nullptr;
    if (FAILED(CoCreateInstance(CLSID_ShellLink, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&shell_link))))
        return {};
    const COMPtr<IShellLinkW> link(shell_link);
    IPersistFile* persist_file = nullptr;
    if (FAILED(link->QueryInterface(IID_PPV_ARGS(&persist_file))))
        return {};
    const COMPtr<IPersistFile> persist(persist_file);
    if (FAILED(persist->Load(location.c_str(), STGM_READ)))
        return {};

    std::wstring buffer(32768, L'\0');
    if (FAILED(link->GetPath(buffer.data(), static_cast<int>(buffer.size()), nullptr, SLGP_RAWPATH)))
        return {};
    auto expand_target = [](const wchar_t* raw) {
        const DWORD count = ExpandEnvironmentStringsW(raw, nullptr, 0);
        if (count < 2 || count > 32768)
            return std::wstring{};
        std::wstring expanded(count, L'\0');
        if (ExpandEnvironmentStringsW(raw, expanded.data(), count) != count)
            return std::wstring{};
        expanded.resize(count - 1);
        return expanded;
    };
    auto target = expand_target(buffer.c_str());
    if (!has_suffix(target, L".exe") || !local_entry(target))
        return {};
    LocalProgram program{std::move(target), {}, {}};
    buffer[0] = L'\0';
    if (SUCCEEDED(link->GetArguments(buffer.data(), static_cast<int>(buffer.size()))))
        program.arguments = buffer.c_str();
    buffer[0] = L'\0';
    if (SUCCEEDED(link->GetWorkingDirectory(buffer.data(), static_cast<int>(buffer.size()))))
        program.working_dir = expand_target(buffer.c_str());
    if (!local_entry(program.working_dir, true))
        program.working_dir = working_folder(program.path);
    link->GetShowCmd(&program.show);
    return program;
}

std::wstring safe_icon_path(const App& app) {
    if (!launch_target(app))
        return {};
    return local_path(app.location) ? local_program(app.location).path : parsing_path(app);
}

} // namespace

std::wstring executable_path() {
    std::wstring path(32768, L'\0');
    const DWORD size = GetModuleFileNameW(nullptr, path.data(), static_cast<DWORD>(path.size()));
    path.resize(size);
    return path;
}

std::wstring settings_path() {
    const auto path = executable_path();
    return path.substr(0, path.find_last_of(L"\\/") + 1) + L"QuietShelf.settings";
}

bool supported_windows() {
    OSVERSIONINFOEXW version{};
    version.dwOSVersionInfoSize = sizeof(version);
    version.dwMajorVersion = 10;
    version.dwMinorVersion = 0;
    version.dwBuildNumber = 22000;
    version.wProductType = VER_NT_WORKSTATION;
    ULONGLONG condition = VerSetConditionMask(0, VER_MAJORVERSION, VER_GREATER_EQUAL);
    condition = VerSetConditionMask(condition, VER_MINORVERSION, VER_GREATER_EQUAL);
    condition = VerSetConditionMask(condition, VER_BUILDNUMBER, VER_GREATER_EQUAL);
    condition = VerSetConditionMask(condition, VER_PRODUCT_TYPE, VER_EQUAL);
    return VerifyVersionInfoW(&version, VER_MAJORVERSION | VER_MINORVERSION | VER_BUILDNUMBER | VER_PRODUCT_TYPE,
        condition) != FALSE;
}

bool can_pin_file(const std::wstring& path) {
    return !local_program(path).path.empty();
}

SetupResult open_startup_setup(HWND owner) {
#if defined(__aarch64__) || defined(_M_ARM64)
    constexpr wchar_t product[] = L"{9F7153BC-6210-5B82-9C84-86EBDAD132F1}";
#elif defined(_WIN64)
    constexpr wchar_t product[] = L"{05A4F998-6C6D-5B12-B575-FE149987026E}";
#else
    constexpr wchar_t product[] = L"{830F05D1-4068-5116-95F0-A4C69D2BB866}";
#endif
    wchar_t folder[1024]{};
    DWORD length = ARRAYSIZE(folder);
    if (MsiGetProductInfoW(product, INSTALLPROPERTY_INSTALLLOCATION, folder, &length) != ERROR_SUCCESS || !length)
        return SetupResult::not_installed;
    std::wstring installed(folder);
    if (installed.back() != L'\\')
        installed += L'\\';
    installed += L"QuietShelf.exe";
    if (CompareStringOrdinal(installed.c_str(), -1, executable_path().c_str(), -1, TRUE) != CSTR_EQUAL)
        return SetupResult::not_installed;

    wchar_t system[MAX_PATH]{};
    const UINT written = GetSystemDirectoryW(system, ARRAYSIZE(system));
    if (!written || written >= ARRAYSIZE(system))
        return SetupResult::failed;
    const auto installer = std::wstring(system) + L"\\msiexec.exe";
    const auto arguments = std::wstring(L"/i ") + product;
    return reinterpret_cast<INT_PTR>(ShellExecuteW(owner, L"open", installer.c_str(), arguments.c_str(),
        nullptr, SW_SHOWNORMAL)) > 32 ? SetupResult::opened : SetupResult::failed;
}

Settings starter_settings() {
    Settings settings;
    settings.pins = {
        {L"File Explorer", L"Microsoft.Windows.Explorer"},
        {L"Notepad", L"Microsoft.WindowsNotepad_8wekyb3d8bbwe!App"},
        {L"Calculator", L"Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"},
        {L"Paint", L"Microsoft.Paint_8wekyb3d8bbwe!App"},
        {L"Clock", L"Microsoft.WindowsAlarms_8wekyb3d8bbwe!App"},
        {L"Terminal", L"Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"}
    };
    return settings;
}

LoadResult read_settings(Settings& settings) {
    const auto path = settings_path();
    HANDLE file = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_DELETE,
        nullptr, OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT, nullptr);
    if (file == INVALID_HANDLE_VALUE)
        return GetLastError() == ERROR_FILE_NOT_FOUND ? LoadResult::missing : LoadResult::invalid;
    LARGE_INTEGER size{};
    FILE_ATTRIBUTE_TAG_INFO attributes{};
    if (GetFileType(file) != FILE_TYPE_DISK ||
        !GetFileInformationByHandleEx(file, FileAttributeTagInfo, &attributes, sizeof(attributes)) ||
        (attributes.FileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)) ||
        !GetFileSizeEx(file, &size) || size.QuadPart <= 0 || size.QuadPart > max_settings_bytes) {
        CloseHandle(file);
        return LoadResult::invalid;
    }
    std::string bytes(static_cast<size_t>(size.QuadPart), '\0');
    DWORD read = 0;
    const bool success = ReadFile(file, bytes.data(), static_cast<DWORD>(bytes.size()), &read, nullptr) != 0;
    CloseHandle(file);
    if (!success || read != bytes.size())
        return LoadResult::invalid;
    const int count = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, bytes.data(), static_cast<int>(read), nullptr, 0);
    if (count <= 0)
        return LoadResult::invalid;
    std::wstring result(count, L'\0');
    MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, bytes.data(), static_cast<int>(read), result.data(), count);
    return deserialize(result, settings) ? LoadResult::loaded : LoadResult::invalid;
}

bool write_settings(const Settings& settings) {
    const auto data = serialize(settings);
    const int count = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, data.data(), static_cast<int>(data.size()),
        nullptr, 0, nullptr, nullptr);
    if (count <= 0 || static_cast<DWORD>(count) > max_settings_bytes)
        return false;
    std::string bytes(count, '\0');
    WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, data.data(), static_cast<int>(data.size()),
        bytes.data(), count, nullptr, nullptr);
    const auto path = settings_path();
    GUID id{};
    wchar_t unique[39]{};
    if (FAILED(CoCreateGuid(&id)) || !StringFromGUID2(id, unique, ARRAYSIZE(unique)))
        return false;
    const auto temp = path + unique + L".tmp";
    HANDLE file = CreateFileW(temp.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (file == INVALID_HANDLE_VALUE)
        return false;
    DWORD written = 0;
    const bool saved = WriteFile(file, bytes.data(), static_cast<DWORD>(bytes.size()), &written, nullptr) &&
        written == bytes.size() && FlushFileBuffers(file);
    CloseHandle(file);
    if (saved && MoveFileExW(temp.c_str(), path.c_str(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH))
        return true;
    DeleteFileW(temp.c_str());
    return false;
}

std::vector<App> installed_apps() {
    std::vector<App> result;
    IShellItem* folder = nullptr;
    if (FAILED(SHGetKnownFolderItem(FOLDERID_AppsFolder, KF_FLAG_DEFAULT, nullptr, IID_PPV_ARGS(&folder))))
        return result;
    const COMPtr<IShellItem> hold_folder(folder);
    IEnumShellItems* items = nullptr;
    if (FAILED(folder->BindToHandler(nullptr, BHID_EnumItems, IID_PPV_ARGS(&items))))
        return result;
    const COMPtr<IEnumShellItems> hold_items(items);
    IShellItem* item = nullptr;
    while (items->Next(1, &item, nullptr) == S_OK) {
        const COMPtr<IShellItem> hold_item(item);
        auto name = shell_name(item, SIGDN_NORMALDISPLAY);
        auto location = shell_name(item, SIGDN_PARENTRELATIVEPARSING);
        App app{std::move(name), std::move(location)};
        if (!app.name.empty() && launch_target(app))
            result.push_back(std::move(app));
    }
    std::stable_sort(result.begin(), result.end(), [](const App& a, const App& b) {
        return StrCmpLogicalW(a.name.c_str(), b.name.c_str()) < 0;
    });
    result.erase(std::unique(result.begin(), result.end(), same_app), result.end());
    return result;
}

bool launch(const App& app) {
    if (!launch_target(app))
        return false;
    const bool file = local_path(app.location);
    const auto program = file ? local_program(app.location) : LocalProgram{};
    if (file && program.path.empty())
        return false;
    PIDLIST_ABSOLUTE id = nullptr;
    if (!file && FAILED(SHParseDisplayName(parsing_path(app).c_str(), nullptr, &id, 0, nullptr)))
        return false;
    const std::unique_ptr<ITEMIDLIST, FreeCOM> hold_id(id);
    SHELLEXECUTEINFOW request{};
    request.cbSize = sizeof(request);
    request.fMask = (id ? SEE_MASK_IDLIST : 0) | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
    request.lpIDList = id;
    request.lpFile = id ? nullptr : program.path.c_str();
    request.lpParameters = program.arguments.empty() ? nullptr : program.arguments.c_str();
    request.lpDirectory = program.working_dir.empty() ? nullptr : program.working_dir.c_str();
    request.nShow = program.show;
    return ShellExecuteExW(&request) != 0;
}

HBITMAP app_bitmap(const App& app, int size) {
    const auto location = safe_icon_path(app);
    IShellItemImageFactory* factory = nullptr;
    if (location.empty() || FAILED(SHCreateItemFromParsingName(location.c_str(), nullptr, IID_PPV_ARGS(&factory))))
        return nullptr;
    const COMPtr<IShellItemImageFactory> hold_factory(factory);
    HBITMAP image = nullptr;
    factory->GetImage(SIZE{size, size}, SIIGBF_ICONONLY, &image);
    return image;
}

HICON app_icon(const App& app) {
    SHFILEINFOW info{};
    const auto location = safe_icon_path(app);
    if (location.empty())
        return nullptr;
    PIDLIST_ABSOLUTE id = nullptr;
    if (!local_path(location) && FAILED(SHParseDisplayName(location.c_str(), nullptr, &id, 0, nullptr)))
        return nullptr;
    const std::unique_ptr<ITEMIDLIST, FreeCOM> hold_id(id);
    const auto argument = id ? reinterpret_cast<LPCWSTR>(id) : location.c_str();
    SHGetFileInfoW(argument, 0, &info, sizeof(info), SHGFI_ICON | SHGFI_LARGEICON | (id ? SHGFI_PIDL : 0));
    return info.hIcon;
}

} // namespace shelf
