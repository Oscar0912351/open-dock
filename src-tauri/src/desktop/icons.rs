//! Skrivebordsikonernes celler, læst fra Explorers egen mappevisning.
//! En tapetkomposition må aldrig lægge sig oven på dem.

use windows::{
    core::{w, Interface},
    Win32::{
        Foundation::{POINT, RECT},
        Graphics::Gdi::ClientToScreen,
        System::{
            Com::{
                CoCreateInstance, CoTaskMemFree, IServiceProvider, CLSCTX_LOCAL_SERVER,
                COINIT_APARTMENTTHREADED,
            },
            Variant::VARIANT,
        },
        UI::{
            Shell::{
                Common::ITEMIDLIST, IEnumIDList, IFolderView2, IShellBrowser, IShellWindows,
                SID_STopLevelBrowser, ShellWindows, FOLDERVIEWMODE, SVGIO_ALLVIEW, SWC_DESKTOP,
                SWFO_NEEDDISPATCH,
            },
            WindowsAndMessaging::{FindWindowExW, IsWindowVisible},
        },
    },
};

use crate::util::ComGuard;

const MAX_ICONS: usize = 2048;

/// Fysiske skærmkoordinater. Tom liste når ikonerne er skjult.
pub fn desktop_icon_rects() -> windows::core::Result<Vec<RECT>> {
    // RPC_E_CHANGED_MODE betyder blot, at tråden allerede har en lejlighed.
    let _com = ComGuard::init(COINIT_APARTMENTTHREADED);
    unsafe {
        let shell: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let location = VARIANT::from(0i32); // CSIDL_DESKTOP
        let mut hwnd = 0;
        let desktop = shell.FindWindowSW(
            &location,
            &VARIANT::default(),
            SWC_DESKTOP,
            &mut hwnd,
            SWFO_NEEDDISPATCH,
        )?;
        let browser: IShellBrowser = desktop
            .cast::<IServiceProvider>()?
            .QueryService(&SID_STopLevelBrowser)?;
        let view = browser.QueryActiveShellView()?;
        let list = FindWindowExW(Some(view.GetWindow()?), None, w!("SysListView32"), None)?;
        if !IsWindowVisible(list).as_bool() {
            return Ok(Vec::new());
        }
        let folder: IFolderView2 = view.cast()?;
        let mut cell = POINT::default();
        folder.GetSpacing(&mut cell)?;
        let (mut mode, mut image) = (FOLDERVIEWMODE::default(), 0);
        folder.GetViewModeAndIconSize(&mut mode, &mut image)?;
        let items: IEnumIDList = folder.Items(SVGIO_ALLVIEW)?;
        let mut rects = Vec::new();
        while rects.len() < MAX_ICONS {
            let mut pidl: [*mut ITEMIDLIST; 1] = [std::ptr::null_mut()];
            let mut fetched = 0;
            if items.Next(&mut pidl, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            let position = folder.GetItemPosition(pidl[0]);
            CoTaskMemFree(Some(pidl[0] as *const _));
            let Ok(mut origin) = position else { continue };
            if !ClientToScreen(list, &mut origin).as_bool() {
                continue;
            }
            rects.push(icon_cell(origin, cell, image));
        }
        Ok(rects)
    }
}

/// Positionen er ikonbilledets hjørne; etiketten er centreret under det og
/// bredere end billedet. Cellen dækker begge dele.
fn icon_cell(origin: POINT, cell: POINT, image: i32) -> RECT {
    let side = (cell.x - image.clamp(0, cell.x)) / 2;
    RECT {
        left: origin.x - side,
        top: origin.y,
        right: origin.x - side + cell.x,
        bottom: origin.y + cell.y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cell_is_centred_on_the_icon_image() {
        let cell = icon_cell(POINT { x: 36, y: 2 }, POINT { x: 120, y: 100 }, 48);
        assert_eq!(
            (cell.left, cell.top, cell.right, cell.bottom),
            (0, 2, 120, 102)
        );
    }
}
