//! Mục "Open in Terminarus" trong menu chuột phải của trình quản lý tệp:
//! Explorer, Nautilus, Nemo, Dolphin và Finder. Chỉ ghi cho người dùng hiện
//! tại, không cần quyền quản trị.
#[cfg(any(unix, test))]
use std::path::{Path, PathBuf};

/// Thư mục, khoảng trống trong thư mục, và ổ đĩa.
#[cfg(windows)]
const PLACES: [&str; 3] = [
    r"Software\Classes\Directory\shell\Terminarus",
    r"Software\Classes\Directory\Background\shell\Terminarus",
    r"Software\Classes\Drive\shell\Terminarus",
];

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

#[cfg(windows)]
pub fn register() -> Result<(), String> {
    use windows_sys::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.display().to_string();
    let set = |key: &str, name: &str, value: &str| {
        let data = wide(value);
        // SAFETY: các chuỗi đều kết thúc bằng 0 và sống qua lời gọi.
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                wide(key).as_ptr(),
                wide(name).as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        };
        (status == 0).then_some(()).ok_or(format!("registry error {status} at {key}"))
    };
    for place in PLACES {
        set(place, "", "Open in Terminarus")?;
        set(place, "Icon", &exe)?;
        // "\." để đường dẫn gốc ổ đĩa ("D:\") không nuốt mất dấu ngoặc kép.
        set(&format!(r"{place}\command"), "", &format!("\"{exe}\" --cwd \"%V\\.\""))?;
    }
    Ok(())
}

#[cfg(windows)]
pub fn unregister() -> Result<(), String> {
    use windows_sys::Win32::System::Registry::{RegDeleteTreeW, HKEY_CURRENT_USER};
    for place in PLACES {
        // SAFETY: chuỗi kết thúc bằng 0; chỉ xoá khoá do chính mình tạo.
        let status = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(place).as_ptr()) };
        // 2 = không có khoá, coi như đã gỡ.
        if status != 0 && status != 2 {
            return Err(format!("registry error {status} at {place}"));
        }
    }
    Ok(())
}

#[cfg(any(unix, test))]
#[cfg_attr(not(unix), allow(dead_code))]
struct Entry {
    path: PathBuf,
    text: String,
    executable: bool,
}

/// Bọc một đối số cho sh.
#[cfg(any(unix, test))]
fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Bọc một đối số cho dòng Exec của tệp .desktop.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn exec_quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            // Một dấu "\" trong Exec phải viết thành hai trong tệp.
            '"' | '`' | '$' => out.extend(['\\', '\\', c]),
            '\\' => out.push_str(r"\\\\"),
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out + "\""
}

/// Nautilus (script), Nemo (action) và Dolphin (service menu).
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn linux_entries(data: &Path, exe: &str) -> Vec<Entry> {
    let script = format!(
        "#!/bin/sh\n# Open in Terminarus\n\
         dir=$(printf '%s' \"$NAUTILUS_SCRIPT_SELECTED_FILE_PATHS\" | head -n 1)\n\
         [ -d \"$dir\" ] || dir=$PWD\n\
         exec {} --cwd \"$dir\"\n",
        shell_quote(exe)
    );
    // %F là thư mục đang chọn, %P là thư mục đang mở.
    let nemo = |selection: &str, place: &str, extra: &str| {
        format!(
            "[Nemo Action]\nName=Open in Terminarus\nIcon-Name=utilities-terminal\n\
             Exec={} --cwd {place}\nSelection={selection}\n{extra}",
            exec_quote(exe)
        )
    };
    let dolphin = format!(
        "[Desktop Entry]\nType=Service\nMimeType=inode/directory;\nActions=openTerminarus\n\n\
         [Desktop Action openTerminarus]\nName=Open in Terminarus\nIcon=utilities-terminal\nExec={} --cwd %f\n",
        exec_quote(exe)
    );
    let entry = |path: &str, text: String, executable| Entry { path: data.join(path), text, executable };
    vec![
        entry("nautilus/scripts/Open in Terminarus", script, true),
        entry("nemo/actions/terminarus-folder.nemo_action", nemo("s", "%F", "Extensions=dir;\n"), false),
        entry("nemo/actions/terminarus-here.nemo_action", nemo("none", "%P", "Extensions=any;\n"), false),
        entry("kio/servicemenus/terminarus.desktop", dolphin, true),
    ]
}

/// Quick Action của Finder: một workflow Automator chạy một dòng shell.
#[cfg(any(target_os = "macos", test))]
fn mac_entries(home: &Path, exe: &str) -> Vec<Entry> {
    let command = format!("for f in \"$@\"; do {} --cwd \"$f\" >/dev/null 2>&1 & done", shell_quote(exe));
    let command = command.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let contents = home.join("Library/Services/Open in Terminarus.workflow/Contents");
    vec![
        Entry { path: contents.join("Info.plist"), text: INFO_PLIST.into(), executable: false },
        Entry { path: contents.join("document.wflow"), text: WORKFLOW.replace("{command}", &command), executable: false },
    ]
}

#[cfg(any(target_os = "macos", test))]
const INFO_PLIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>NSServices</key>
    <array>
        <dict>
            <key>NSMenuItem</key>
            <dict><key>default</key><string>Open in Terminarus</string></dict>
            <key>NSMessage</key><string>runWorkflowAsService</string>
            <key>NSSendFileTypes</key>
            <array><string>public.folder</string></array>
        </dict>
    </array>
</dict>
</plist>
"#;

#[cfg(any(target_os = "macos", test))]
const WORKFLOW: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>AMApplicationBuild</key><string>523</string>
    <key>AMApplicationVersion</key><string>2.10</string>
    <key>AMDocumentVersion</key><string>2</string>
    <key>actions</key>
    <array>
        <dict>
            <key>action</key>
            <dict>
                <key>AMAccepts</key>
                <dict>
                    <key>Container</key><string>List</string>
                    <key>Optional</key><true/>
                    <key>Types</key><array><string>com.apple.cocoa.string</string></array>
                </dict>
                <key>AMActionVersion</key><string>2.0.3</string>
                <key>AMApplication</key><array><string>Automator</string></array>
                <key>AMProvides</key>
                <dict>
                    <key>Container</key><string>List</string>
                    <key>Types</key><array><string>com.apple.cocoa.string</string></array>
                </dict>
                <key>ActionBundlePath</key><string>/System/Library/Automator/Run Shell Script.action</string>
                <key>ActionName</key><string>Run Shell Script</string>
                <key>ActionParameters</key>
                <dict>
                    <key>COMMAND_STRING</key><string>{command}</string>
                    <key>CheckedForUserDefaultShell</key><true/>
                    <key>inputMethod</key><integer>1</integer>
                    <key>shell</key><string>/bin/sh</string>
                    <key>source</key><string></string>
                </dict>
                <key>BundleIdentifier</key><string>com.apple.RunShellScript</string>
                <key>CFBundleVersion</key><string>2.0.3</string>
                <key>Class Name</key><string>RunShellScriptAction</string>
                <key>InputUUID</key><string>5B1C2E0A-1111-4C8E-9D0A-7E1F00000001</string>
                <key>OutputUUID</key><string>5B1C2E0A-1111-4C8E-9D0A-7E1F00000002</string>
                <key>UUID</key><string>5B1C2E0A-1111-4C8E-9D0A-7E1F00000003</string>
            </dict>
            <key>isViewVisible</key><true/>
        </dict>
    </array>
    <key>connectors</key><dict/>
    <key>workflowMetaData</key>
    <dict>
        <key>serviceInputTypeIdentifier</key><string>com.apple.Automator.fileSystemObject.folder</string>
        <key>serviceOutputTypeIdentifier</key><string>com.apple.Automator.nothing</string>
        <key>serviceProcessesInput</key><integer>0</integer>
        <key>workflowTypeIdentifier</key><string>com.apple.Automator.servicesMenu</string>
    </dict>
</dict>
</plist>
"#;

#[cfg(unix)]
fn entries() -> Result<Vec<Entry>, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.display().to_string();
    #[cfg(target_os = "macos")]
    return Ok(mac_entries(&dirs::home_dir().ok_or("no home directory")?, &exe));
    #[cfg(not(target_os = "macos"))]
    Ok(linux_entries(&dirs::data_dir().ok_or("no data directory")?, &exe))
}

#[cfg(unix)]
fn write(entry: &Entry) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(dir) = entry.path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&entry.path, &entry.text)?;
    let mode = if entry.executable { 0o755 } else { 0o644 };
    std::fs::set_permissions(&entry.path, std::fs::Permissions::from_mode(mode))
}

#[cfg(unix)]
pub fn register() -> Result<(), String> {
    for entry in entries()? {
        write(&entry).map_err(|e| format!("{}: {e}", entry.path.display()))?;
        println!("{}", entry.path.display());
    }
    Ok(())
}

#[cfg(unix)]
pub fn unregister() -> Result<(), String> {
    for entry in entries()? {
        match std::fs::remove_file(&entry.path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{}: {e}", entry.path.display())),
            _ => {}
        }
    }
    // Workflow trên macOS là cả một thư mục; chỉ xoá khi đã rỗng.
    #[cfg(target_os = "macos")]
    if let Some(contents) = entries()?.first().and_then(|e| e.path.parent().map(Path::to_path_buf)) {
        let _ = std::fs::remove_dir(&contents);
        let _ = contents.parent().map(std::fs::remove_dir);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_with_quotes_and_spaces_stay_one_argument() {
        assert_eq!(shell_quote("/a b/it's"), r"'/a b/it'\''s'");
        assert_eq!(exec_quote("/a b/$x%"), "\"/a b/\\\\$x%%\"");
        let entries = linux_entries(Path::new("/data"), "/opt/my apps/terminarus");
        assert_eq!(entries.len(), 4);
        assert!(entries[0].text.contains("exec '/opt/my apps/terminarus' --cwd \"$dir\""));
        assert!(entries[3].text.contains("Exec=\"/opt/my apps/terminarus\" --cwd %f"));
        let mac = mac_entries(Path::new("/Users/a"), "/Apps/T&C/terminarus");
        assert!(mac[1].text.contains("'/Apps/T&amp;C/terminarus' --cwd \"$f\" &gt;/dev/null 2&gt;&amp;1 &amp; done"));
    }

    /// Chạy thật mục menu với một chương trình giả ghi lại đối số nó nhận.
    #[cfg(unix)]
    #[test]
    fn the_menu_entry_passes_the_folder() {
        let root = std::env::temp_dir().join(format!("terminarus-menu-{}", std::process::id()));
        let folder = root.join("du an's");
        let (fake, log) = (root.join("fake terminal"), root.join("args"));
        std::fs::create_dir_all(&folder).unwrap();
        let script = format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > {}\n", shell_quote(log.to_str().unwrap()));
        write(&Entry { path: fake.clone(), text: script, executable: true }).unwrap();
        let exe = fake.to_str().unwrap();

        #[cfg(not(target_os = "macos"))]
        {
            let entries = linux_entries(&root, exe);
            write(&entries[0]).unwrap();
            let status = std::process::Command::new(&entries[0].path)
                .env("NAUTILUS_SCRIPT_SELECTED_FILE_PATHS", format!("{}\n", folder.display()))
                .status()
                .unwrap();
            assert!(status.success());
        }
        #[cfg(target_os = "macos")]
        {
            let entries = mac_entries(&root, exe);
            for entry in &entries {
                write(entry).unwrap();
                let lint = std::process::Command::new("plutil").arg("-lint").arg(&entry.path).status().unwrap();
                assert!(lint.success());
            }
            let workflow = root.join("Library/Services/Open in Terminarus.workflow");
            let status = std::process::Command::new("automator").arg("-i").arg(&folder).arg(workflow).status().unwrap();
            assert!(status.success());
        }

        // Finder chạy nền, nên chờ chương trình giả ghi xong.
        let expected = format!("--cwd\n{}", folder.display());
        let mut got = String::new();
        for _ in 0..50 {
            got = std::fs::read_to_string(&log).unwrap_or_default();
            if !got.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let _ = std::fs::remove_dir_all(&root);
        // Finder thêm dấu "/" sau thư mục, và đường dẫn tạm có thể là liên kết.
        assert!(got.trim_end().trim_end_matches('/').ends_with(expected.trim_start_matches("--cwd\n")), "{got}");
        assert!(got.starts_with("--cwd\n"), "{got}");
    }
}
