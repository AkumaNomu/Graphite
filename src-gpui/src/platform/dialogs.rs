use std::path::{Path, PathBuf};

use graphite_core::error::AppError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogOutcome<T> {
    Selected(T),
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct FileFilterSpec {
    pub name: String,
    /// Semicolon-separated Windows filter pattern, e.g. `"*.md;*.mdx;*.markdown"`.
    pub pattern: String,
}

impl FileFilterSpec {
    pub fn from_extensions(name: impl Into<String>, extensions: &[&str]) -> Self {
        let pattern = extensions
            .iter()
            .map(|ext| format!("*.{}", ext.trim_start_matches('.')))
            .collect::<Vec<_>>()
            .join(";");
        Self {
            name: name.into(),
            pattern,
        }
    }
}

/// Opens a native Windows folder picker (`FOS_PICKFOLDERS`).
pub fn pick_folder(
    title: &str,
    initial_dir: Option<&Path>,
) -> Result<DialogOutcome<PathBuf>, AppError> {
    Ok(
        match run_open_dialog(title, initial_dir, &[], true, false)? {
            DialogOutcome::Selected(paths) => paths
                .into_iter()
                .next()
                .map_or(DialogOutcome::Cancelled, DialogOutcome::Selected),
            DialogOutcome::Cancelled => DialogOutcome::Cancelled,
        },
    )
}

/// Opens a native Windows file open dialog with filters.
pub fn pick_open_file(
    title: &str,
    initial_dir: Option<&Path>,
    filters: &[FileFilterSpec],
) -> Result<DialogOutcome<PathBuf>, AppError> {
    Ok(
        match run_open_dialog(title, initial_dir, filters, false, false)? {
            DialogOutcome::Selected(paths) => paths
                .into_iter()
                .next()
                .map_or(DialogOutcome::Cancelled, DialogOutcome::Selected),
            DialogOutcome::Cancelled => DialogOutcome::Cancelled,
        },
    )
}

pub fn pick_open_files(
    title: &str,
    initial_dir: Option<&Path>,
    filters: &[FileFilterSpec],
) -> Result<DialogOutcome<Vec<PathBuf>>, AppError> {
    run_open_dialog(title, initial_dir, filters, false, true)
}

/// Opens a native Windows file save dialog with filters and suggested filename.
pub fn pick_save_file(
    title: &str,
    suggested_name: Option<&str>,
    initial_dir: Option<&Path>,
    filters: &[FileFilterSpec],
) -> Result<DialogOutcome<PathBuf>, AppError> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::ERROR_CANCELLED;
        use windows::Win32::System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize,
        };
        use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
        use windows::Win32::UI::Shell::{
            FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FileSaveDialog, IFileSaveDialog,
            SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
        };
        use windows::core::{HSTRING, PCWSTR};

        unsafe {
            let co_init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let should_uninit = co_init.is_ok();

            let result = (|| -> Result<DialogOutcome<PathBuf>, AppError> {
                let dialog: IFileSaveDialog =
                    CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).map_err(
                        |err| AppError::Infrastructure {
                            code: "DIALOG_ERROR",
                            message: format!("failed to create save dialog: {err}"),
                        },
                    )?;

                let title_w = HSTRING::from(title);
                let _ = dialog.SetTitle(&title_w);
                let _ = dialog.SetOptions(FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT);

                if let Some(name) = suggested_name.filter(|s| !s.is_empty()) {
                    let name_w = HSTRING::from(name);
                    let _ = dialog.SetFileName(&name_w);
                }
                if let Some(dir) = initial_dir.filter(|d| d.is_dir()) {
                    let dir_w = HSTRING::from(dir.as_os_str());
                    if let Ok(item) =
                        SHCreateItemFromParsingName::<_, _, windows::Win32::UI::Shell::IShellItem>(
                            &dir_w, None,
                        )
                    {
                        let _ = dialog.SetFolder(&item);
                    }
                }

                let owned_specs: Vec<(HSTRING, HSTRING)> = filters
                    .iter()
                    .map(|f| (HSTRING::from(&f.name), HSTRING::from(&f.pattern)))
                    .collect();
                let raw_specs: Vec<COMDLG_FILTERSPEC> = owned_specs
                    .iter()
                    .map(|(name, pat)| COMDLG_FILTERSPEC {
                        pszName: PCWSTR(name.as_ptr()),
                        pszSpec: PCWSTR(pat.as_ptr()),
                    })
                    .collect();
                if !raw_specs.is_empty() {
                    let _ = dialog.SetFileTypes(&raw_specs);
                }

                match dialog.Show(None) {
                    Ok(()) => {
                        let item = dialog.GetResult().map_err(|err| AppError::Infrastructure {
                            code: "DIALOG_ERROR",
                            message: format!("failed to read save dialog result: {err}"),
                        })?;
                        let raw_path = item.GetDisplayName(SIGDN_FILESYSPATH).map_err(|err| {
                            AppError::Infrastructure {
                                code: "DIALOG_ERROR",
                                message: format!("failed to read save path: {err}"),
                            }
                        })?;
                        let path_str = raw_path.to_string().unwrap_or_default();
                        CoTaskMemFree(Some(raw_path.0.cast()));
                        if path_str.is_empty() {
                            Ok(DialogOutcome::Cancelled)
                        } else {
                            Ok(DialogOutcome::Selected(PathBuf::from(path_str)))
                        }
                    }
                    Err(err) if err.code() == ERROR_CANCELLED.to_hresult() => {
                        Ok(DialogOutcome::Cancelled)
                    }
                    Err(err) => Err(AppError::Infrastructure {
                        code: "DIALOG_ERROR",
                        message: format!("save dialog failed: {err}"),
                    }),
                }
            })();

            if should_uninit {
                CoUninitialize();
            }
            result
        }
    }
    #[cfg(not(windows))]
    {
        linux_save_dialog(title, suggested_name, initial_dir, filters)
    }
}

fn run_open_dialog(
    title: &str,
    initial_dir: Option<&Path>,
    filters: &[FileFilterSpec],
    folders_only: bool,
    multiple: bool,
) -> Result<DialogOutcome<Vec<PathBuf>>, AppError> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::ERROR_CANCELLED;
        use windows::Win32::System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize,
        };
        use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
        use windows::Win32::UI::Shell::{
            FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST,
            FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, IShellItem,
            SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
        };
        use windows::core::{HSTRING, PCWSTR};

        unsafe {
            let co_init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let should_uninit = co_init.is_ok();

            let result = (|| -> Result<DialogOutcome<Vec<PathBuf>>, AppError> {
                let dialog: IFileOpenDialog =
                    CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(
                        |err| AppError::Infrastructure {
                            code: "DIALOG_ERROR",
                            message: format!("failed to create open dialog: {err}"),
                        },
                    )?;

                let title_w = HSTRING::from(title);
                let _ = dialog.SetTitle(&title_w);
                let mut opts = FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST;
                if folders_only {
                    opts |= FOS_PICKFOLDERS;
                } else {
                    opts |= FOS_FILEMUSTEXIST;
                }
                if multiple {
                    opts |= FOS_ALLOWMULTISELECT;
                }
                let _ = dialog.SetOptions(opts);

                if let Some(dir) = initial_dir.filter(|d| d.is_dir()) {
                    let dir_w = HSTRING::from(dir.as_os_str());
                    if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&dir_w, None)
                    {
                        let _ = dialog.SetFolder(&item);
                    }
                }

                let owned_specs: Vec<(HSTRING, HSTRING)> = filters
                    .iter()
                    .map(|f| (HSTRING::from(&f.name), HSTRING::from(&f.pattern)))
                    .collect();
                let raw_specs: Vec<COMDLG_FILTERSPEC> = owned_specs
                    .iter()
                    .map(|(name, pat)| COMDLG_FILTERSPEC {
                        pszName: PCWSTR(name.as_ptr()),
                        pszSpec: PCWSTR(pat.as_ptr()),
                    })
                    .collect();
                if !folders_only && !raw_specs.is_empty() {
                    let _ = dialog.SetFileTypes(&raw_specs);
                }

                match dialog.Show(None) {
                    Ok(()) => {
                        let items =
                            dialog
                                .GetResults()
                                .map_err(|err| AppError::Infrastructure {
                                    code: "DIALOG_ERROR",
                                    message: format!("failed to read open dialog results: {err}"),
                                })?;
                        let count = items.GetCount().map_err(|err| AppError::Infrastructure {
                            code: "DIALOG_ERROR",
                            message: format!("failed to count selected files: {err}"),
                        })?;
                        let mut paths = Vec::new();
                        for index in 0..count {
                            let item =
                                items
                                    .GetItemAt(index)
                                    .map_err(|err| AppError::Infrastructure {
                                        code: "DIALOG_ERROR",
                                        message: format!("failed to read selected item: {err}"),
                                    })?;
                            let raw_path =
                                item.GetDisplayName(SIGDN_FILESYSPATH).map_err(|err| {
                                    AppError::Infrastructure {
                                        code: "DIALOG_ERROR",
                                        message: format!("failed to read selected path: {err}"),
                                    }
                                })?;
                            let path_str = raw_path.to_string().unwrap_or_default();
                            CoTaskMemFree(Some(raw_path.0.cast()));
                            if !path_str.is_empty() {
                                paths.push(PathBuf::from(path_str));
                            }
                        }
                        if paths.is_empty() {
                            Ok(DialogOutcome::Cancelled)
                        } else {
                            Ok(DialogOutcome::Selected(paths))
                        }
                    }
                    Err(err) if err.code() == ERROR_CANCELLED.to_hresult() => {
                        Ok(DialogOutcome::Cancelled)
                    }
                    Err(err) => Err(AppError::Infrastructure {
                        code: "DIALOG_ERROR",
                        message: format!("open dialog failed: {err}"),
                    }),
                }
            })();

            if should_uninit {
                CoUninitialize();
            }
            result
        }
    }
    #[cfg(not(windows))]
    {
        linux_open_dialog(title, initial_dir, filters, folders_only, multiple)
    }
}

#[cfg(not(windows))]
fn linux_open_dialog(
    title: &str,
    initial_dir: Option<&Path>,
    filters: &[FileFilterSpec],
    folders_only: bool,
    multiple: bool,
) -> Result<DialogOutcome<Vec<PathBuf>>, AppError> {
    let mut cmd = std::process::Command::new("zenity");
    cmd.arg("--file-selection").arg(format!("--title={title}"));
    if folders_only {
        cmd.arg("--directory");
    }
    if multiple {
        cmd.arg("--multiple").arg("--separator=\n");
    }
    if let Some(dir) = initial_dir.filter(|d| d.is_dir()) {
        cmd.arg(format!("--filename={}/", dir.display()));
    }
    for f in filters {
        let pats = f.pattern.replace(';', " ");
        cmd.arg(format!("--file-filter={} | {}", f.name, pats));
    }
    let out = cmd.output().map_err(|err| AppError::Infrastructure {
        code: "DIALOG_ERROR",
        message: format!("failed to launch zenity file dialog: {err}"),
    })?;
    if !out.status.success() {
        return Ok(DialogOutcome::Cancelled);
    }
    let selected = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if selected.is_empty() {
        Ok(DialogOutcome::Cancelled)
    } else {
        Ok(DialogOutcome::Selected(
            selected.lines().map(PathBuf::from).collect(),
        ))
    }
}

#[cfg(not(windows))]
fn linux_save_dialog(
    title: &str,
    suggested_name: Option<&str>,
    initial_dir: Option<&Path>,
    filters: &[FileFilterSpec],
) -> Result<DialogOutcome<PathBuf>, AppError> {
    let mut cmd = std::process::Command::new("zenity");
    cmd.arg("--file-selection")
        .arg("--save")
        .arg("--confirm-overwrite")
        .arg(format!("--title={title}"));
    if let Some(dir) = initial_dir.filter(|d| d.is_dir()) {
        let file = suggested_name.unwrap_or("document");
        cmd.arg(format!("--filename={}/{file}", dir.display()));
    } else if let Some(file) = suggested_name.filter(|s| !s.is_empty()) {
        cmd.arg(format!("--filename={file}"));
    }
    for f in filters {
        let pats = f.pattern.replace(';', " ");
        cmd.arg(format!("--file-filter={} | {}", f.name, pats));
    }
    let out = cmd.output().map_err(|err| AppError::Infrastructure {
        code: "DIALOG_ERROR",
        message: format!("failed to launch zenity save dialog: {err}"),
    })?;
    if !out.status.success() {
        return Ok(DialogOutcome::Cancelled);
    }
    let selected = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if selected.is_empty() {
        Ok(DialogOutcome::Cancelled)
    } else {
        Ok(DialogOutcome::Selected(PathBuf::from(selected)))
    }
}
