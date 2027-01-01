#[path = "../big5/mod.rs"]
mod big5;
#[path = "../computer/mod.rs"]
mod computer;
#[cfg(windows)]
#[path = "../flowptt_on_the_desktop/mod.rs"]
mod flowptt_on_the_desktop;
#[cfg(windows)]
#[path = "../powershell/mod.rs"]
mod powershell;

#[path = "../bundled_font.rs"]
mod bundled_font;
#[path = "../cell_metrics.rs"]
mod cell_metrics;
#[path = "../comment.rs"]
mod comment;
#[path = "../comment_list.rs"]
mod comment_list;
#[path = "../destination.rs"]
mod destination;
#[path = "../exe_swap.rs"]
mod exe_swap;
#[cfg(windows)]
#[path = "../failure_notice_on_windows.rs"]
mod failure_notice_on_windows;
#[path = "../grid_placement.rs"]
mod grid_placement;
#[path = "../keys.rs"]
mod keys;
#[path = "../launch.rs"]
mod launch;
#[path = "../link_mark.rs"]
mod link_mark;
#[path = "../long_page.rs"]
mod long_page;
#[path = "../paint_plan.rs"]
mod paint_plan;
#[path = "../palette.rs"]
mod palette;
#[path = "../pasted_text.rs"]
mod pasted_text;
#[path = "../picture_address.rs"]
mod picture_address;
#[path = "../settings_file.rs"]
mod settings_file;
#[cfg(windows)]
#[path = "../single_instance.rs"]
mod single_instance;
#[cfg(windows)]
#[path = "../starting_twice_on_windows.rs"]
mod starting_twice_on_windows;
#[cfg(windows)]
#[path = "../version_info_on_windows.rs"]
mod version_info_on_windows;
#[path = "../web_address.rs"]
mod web_address;
#[path = "../web_client.rs"]
mod web_client;
#[path = "../window_place.rs"]
mod window_place;
#[path = "../x_post.rs"]
mod x_post;
