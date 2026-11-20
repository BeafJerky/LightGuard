//! 临时诊断：枚举 SHCreateDataObject 数据对象的可用格式（验证 CF_HDROP 是否存在）。
//! 运行：cargo run --example drag_formats

#[cfg(windows)]
fn main() {
    use windows::core::{PCWSTR, HRESULT};
    use windows::Win32::System::Com::{
        CoInitializeEx, IDataObject, DATADIR_GET, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::System::Ole::OleInitialize;
    use windows::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHCreateDataObject};

    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        println!("CoInitializeEx: {hr:?}");
        let hr = OleInitialize(None);
        println!("OleInitialize: {hr:?}");

        let path = "C:\\Windows\\win.ini";
        let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        let pidl = ILCreateFromPathW(PCWSTR(wide.as_ptr()));
        println!("pidl null: {}", pidl.is_null());

        let parent = ILCreateFromPathW(PCWSTR(
            "C:\\Windows\0".encode_utf16().collect::<Vec<u16>>().as_ptr(),
        ));
        let child = windows::Win32::UI::Shell::ILFindLastID(pidl);
        println!("parent null: {} child null: {}", parent.is_null(), child.is_null());

        for (label, folder, items) in [
            ("absolute+None", None, vec![pidl as *const _]),
            ("parent+relative", Some(parent as *const _), vec![child as *const _]),
        ] {
            let data: IDataObject = match SHCreateDataObject(folder, Some(&items), None) {
                Ok(d) => d,
                Err(e) => {
                    println!("{label}: create failed {e}");
                    continue;
                }
            };
            let enumerator = match data.EnumFormatEtc(DATADIR_GET.0 as u32) {
                Ok(e) => e,
                Err(e) => {
                    println!("{label}: enum failed {e}");
                    continue;
                }
            };
            let mut count = 0;
            loop {
                let mut fmt = [windows::Win32::System::Com::FORMATETC::default(); 1];
                let mut fetched = 0u32;
                let hr: HRESULT = enumerator.Next(&mut fmt, Some(&mut fetched));
                if hr.is_err() || fetched == 0 {
                    break;
                }
                count += 1;
                println!("{label}: format cf={} tymed={:?}", fmt[0].cfFormat, fmt[0].tymed);
            }
            println!("{label}: total formats = {count}");
        }
        ILFree(Some(pidl));
        ILFree(Some(parent));

        // 模拟资源管理器落下：GetData(CF_HDROP) + DragQueryFileW 读出路径。
        let parent2 = ILCreateFromPathW(PCWSTR(
            "C:\\Windows\0".encode_utf16().collect::<Vec<u16>>().as_ptr(),
        ));
        let full2 = ILCreateFromPathW(PCWSTR(wide.as_ptr()));
        let child2 = windows::Win32::UI::Shell::ILFindLastID(full2);
        let items2 = [child2 as *const _];
        let data2: IDataObject = SHCreateDataObject(Some(parent2), Some(&items2), None).expect("data2");
        let fmt = windows::Win32::System::Com::FORMATETC {
            cfFormat: 15, // CF_HDROP
            ptd: std::ptr::null_mut(),
            dwAspect: windows::Win32::System::Com::DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: windows::Win32::System::Com::TYMED_HGLOBAL.0 as u32,
        };
        let medium = data2.GetData(&fmt).expect("GetData CF_HDROP");
        let hdrop = windows::Win32::UI::Shell::HDROP(medium.u.hGlobal.0);
        let count = windows::Win32::UI::Shell::DragQueryFileW(hdrop, u32::MAX, None);
        println!("CF_HDROP file count = {count}");
        for i in 0..count {
            let len = windows::Win32::UI::Shell::DragQueryFileW(hdrop, i, None);
            let mut buf = vec![0u16; len as usize + 1];
            windows::Win32::UI::Shell::DragQueryFileW(hdrop, i, Some(&mut buf));
            println!("dropped path = {}", String::from_utf16_lossy(&buf[..len as usize]));
        }
        ILFree(Some(full2));
        ILFree(Some(parent2));
    }
}

#[cfg(not(windows))]
fn main() {
    println!("windows only");
}