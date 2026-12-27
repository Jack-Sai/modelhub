pub mod db;

pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("启动 ModelHub 失败");
}
