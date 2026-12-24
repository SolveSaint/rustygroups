//! Ask the shell for the final names, including its automatic collision suffixes.
use super::*;
use windows::core::Result;

#[windows::core::implement(IFileOperationProgressSink)]
struct Sink(Arc<Mutex<Vec<PathBuf>>>);

impl Sink_Impl {
    fn record(&self, item: Option<&IShellItem>) {
        unsafe {
            let Some(p) = item.and_then(|i| i.GetDisplayName(SIGDN_FILESYSPATH).ok()) else { return };
            let path = p.to_string();
            CoTaskMemFree(Some(p.0 as *const _));
            if let Ok(path) = path {
                self.0.lock().unwrap().push(path.into());
            }
        }
    }
}

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: windows_core::HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Option<&IShellItem>, _: &windows_core::PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Option<&IShellItem>,
        _: &windows_core::PCWSTR,
        _: windows_core::HRESULT,
        _: Option<&IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Option<&IShellItem>, _: Option<&IShellItem>, _: &windows_core::PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Option<&IShellItem>,
        _: Option<&IShellItem>,
        _: &windows_core::PCWSTR,
        hrmove: windows_core::HRESULT,
        psinewlycreated: Option<&IShellItem>,
    ) -> Result<()> {
        if hrmove.is_ok() {
            self.record(psinewlycreated);
        }
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Option<&IShellItem>, _: Option<&IShellItem>, _: &windows_core::PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Option<&IShellItem>,
        _: Option<&IShellItem>,
        _: &windows_core::PCWSTR,
        hrcopy: windows_core::HRESULT,
        psinewlycreated: Option<&IShellItem>,
    ) -> Result<()> {
        if hrcopy.is_ok() {
            self.record(psinewlycreated);
        }
        Ok(())
    }
    fn PreDeleteItem(&self, _: u32, _: Option<&IShellItem>) -> Result<()> {
        Ok(())
    }
    fn PostDeleteItem(&self, _: u32, _: Option<&IShellItem>, _: windows_core::HRESULT, _: Option<&IShellItem>) -> Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Option<&IShellItem>, _: &windows_core::PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Option<&IShellItem>,
        _: &windows_core::PCWSTR,
        _: &windows_core::PCWSTR,
        _: u32,
        _: windows_core::HRESULT,
        _: Option<&IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

pub(super) fn run(hwnd: HWND, paths: &[PathBuf], folder: &Path, cut: bool, added: &mut Vec<PathBuf>) -> Result<bool> {
    let results = Arc::new(Mutex::new(Vec::new()));
    let sink: IFileOperationProgressSink = Sink(results.clone()).into();
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        if !hwnd.0.is_null() {
            op.SetOwnerWindow(hwnd)?;
        }
        op.SetOperationFlags(FOFX_ADDUNDORECORD | FOF_RENAMEONCOLLISION | FOF_NOCONFIRMMKDIR)?;
        let to: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide(folder).as_ptr()), None)?;
        for p in paths {
            let from: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide(p).as_ptr()), None)?;
            if cut {
                op.MoveItem(&from, &to, PCWSTR::null(), &sink)?;
            } else {
                op.CopyItem(&from, &to, PCWSTR::null(), &sink)?;
            }
        }
        let result = op.PerformOperations();
        // Even a cancelled batch may have completed a subset of the files.
        let mut items = results.lock().unwrap();
        items.retain(|p| p.parent().is_some_and(|dir| config::same(dir, folder)));
        let complete = items.len() == paths.len();
        added.append(&mut items);
        drop(items);
        result?;
        Ok(complete && !op.GetAnyOperationsAborted()?.as_bool())
    }
}
