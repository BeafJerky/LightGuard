//! Windows 原生 OLE 拖出：把本地文件交给资源管理器。仅复制，不移动。
//!
//! 语义：本地路径 → PIDL 数组 → `SHCreateDataObject` 生成 `IDataObject` →
//! `DoDragDrop` 进入系统拖拽循环。`IDropSource` 只允许复制（`DROPEFFECT_COPY`），
//! 松开左键落下、按 Esc 取消。本模块仅在 Windows 编译。
#![cfg(windows)]

use windows::core::{implement, BOOL, HRESULT, PCWSTR};
use windows::Win32::Foundation::{
    DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, S_OK,
};
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::{
    DoDragDrop, IDropSource, IDropSource_Impl, DROPEFFECT, DROPEFFECT_COPY,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHCreateDataObject};

use crate::ssh::error::SshError;

/// 一次拖出的终态：落下（目标接收）或取消（Esc / 松开到无效区域）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragOutOutcome {
    Dropped,
    Canceled,
}

/// 只复制的拖拽源：松开左键即落下，Esc 取消，光标交给系统默认。
///
/// windows 0.62 的 `#[implement]` 生成内部 COM 身份类型 `CopyDropSource_Impl`，
/// 接口 trait 需实现在该内部类型上（`self` 经 Deref 指向外层 `CopyDropSource`）。
#[implement(IDropSource)]
struct CopyDropSource;

#[allow(non_snake_case)]
impl IDropSource_Impl for CopyDropSource_Impl {
    fn QueryContinueDrag(&self, fescapepressed: BOOL, grfkeystate: MODIFIERKEYS_FLAGS) -> HRESULT {
        if fescapepressed.as_bool() {
            return DRAGDROP_S_CANCEL;
        }
        // MK_LBUTTON = 0x0001；松开左键即落下。
        if !grfkeystate.contains(MK_LBUTTON) {
            return DRAGDROP_S_DROP;
        }
        S_OK
    }

    fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// 把 `paths` 指向的本地文件以「仅复制」方式拖出到系统（资源管理器等）。
///
/// `hwnd` 为主窗口句柄；`DoDragDrop` 本身不需要它，保留参数是为了与调用方
/// （`drag_probe` / 后续 `drag_out_files` 命令）及 `SHDoDragDrop` 的签名保持一致。
/// 必须在主线程（STA）调用，`DoDragDrop` 会阻塞直到拖拽结束。
pub fn drag_out_files(hwnd: isize, paths: &[String]) -> Result<DragOutOutcome, SshError> {
    let _ = hwnd;
    if paths.is_empty() {
        return Err(SshError::invalid_input("没有可拖出的文件"));
    }
    unsafe {
        let mut pidls: Vec<*const ITEMIDLIST> = Vec::new();
        for p in paths {
            let wide: Vec<u16> = p.encode_utf16().chain(std::iter::once(0)).collect();
            let pidl = ILCreateFromPathW(PCWSTR(wide.as_ptr()));
            if pidl.is_null() {
                for prev in &pidls {
                    ILFree(Some(*prev));
                }
                return Err(SshError::transfer_failed(format!("无法创建拖拽项：{p}")));
            }
            pidls.push(pidl);
        }

        // SHCreateDataObject 会复制 PIDL 快照；无论成败都先释放原始 PIDL，避免泄漏。
        let data = SHCreateDataObject(None, Some(&pidls), None);
        for pidl in &pidls {
            ILFree(Some(*pidl));
        }
        let data: IDataObject =
            data.map_err(|_| SshError::transfer_failed("创建拖拽数据对象失败"))?;

        let source: IDropSource = CopyDropSource.into();
        let mut effect = DROPEFFECT_COPY;
        let hr = DoDragDrop(&data, &source, DROPEFFECT_COPY, &mut effect);
        if hr == DRAGDROP_S_DROP {
            return Ok(DragOutOutcome::Dropped);
        }
        if hr == DRAGDROP_S_CANCEL {
            return Ok(DragOutOutcome::Canceled);
        }
        Err(SshError::transfer_failed(format!("拖拽失败：{hr:?}")))
    }
}