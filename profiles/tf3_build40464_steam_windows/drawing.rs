//! Steam Windows 40464. The viewer now inserts and removes a raw
//! renderer pointer inline. Only vector growth remains a function.
#[path = "../tf3_build40444_steam_windows/drawing.rs"]
#[allow(dead_code)]
mod legacy;
pub use legacy::{
    APPLY_TARGET, CALL_TARGET, CLEAR_TARGET, CREATE_TARGET, DESTROY_TARGET, END_HEIGHTS_TARGET,
    EVALUATE_TARGET, FILL_TARGET, GAME_UI_DTOR_TARGET, UPLOAD_LEN,
};

pub const ADD_TARGET: &str = "ProposalViewer/append renderable";
pub const REMOVE_TARGET: &str = "ProposalViewer/remove renderable";
pub const GROW_TARGET: &str = "CRendererComponent/grow renderable list";

pub const GAME_UI_FIELD: (&str, &[u8]) =
    ("UI::CMenuUI::StartGame/CGameUI store", &[0x48, 0x89, 0x86]);
pub const FACTORY_FIELD: (&str, &[u8]) = ("UI::CGameUI/RendererFactory read", &[0x48, 0x8B, 0x8B]);
pub const MAIN_VIEW_FIELD: (&str, &[u8]) = ("UI::CGameUI/mainView read", &[0x49, 0x8B, 0x9E]);
pub const MODEL_DATA_FIELD: (&str, &[u8]) = ("ProposalViewer/ModelData read", &[0x48, 0x8B, 0x88]);
pub const UPLOAD_FIELD: (&str, &[u8]) =
    ("BuilderRenderer::EndHeightMod/upload flag", &[0x80, 0xBB]);
