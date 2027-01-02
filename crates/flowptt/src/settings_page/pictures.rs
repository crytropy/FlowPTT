use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, div};

use super::{
    SettingsPage,
    controls::{Row, group},
};
use crate::{
    long_page::Section,
    picture_size::PictureSize,
    segments::{Choice, segments},
    settings::{PictureSettings, Settings},
};

impl SettingsPage {
    pub(super) fn pictures(&self, cx: &App) -> AnyElement {
        let sizes = [
            ("本文", Section::Body),
            ("簽名檔", Section::Signature),
            ("推文", Section::Comments),
        ];
        let animate = self.switch(
            "GIF 自動播放",
            |settings| settings.pictures.animate,
            |settings, animate| settings.pictures.animate = animate,
            cx,
        );
        let posts = self.switch(
            "X 貼文預覽",
            |settings| settings.pictures.posts_on_x,
            |settings, shows| settings.pictures.posts_on_x = shows,
            cx,
        );
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(group(
                "文章裡的圖",
                sizes.map(|(title, section)| {
                    Row::new(title).control(self.picture_size(title, section, cx))
                }),
                cx,
            ))
            .child(group(
                "動畫與 X 貼文",
                [
                    Row::new("GIF 自動播放").control(animate),
                    Row::new("X 貼文預覽")
                        .description("內容由 FxTwitter 提供，它會看到你的 IP 和開了哪則貼文")
                        .control(posts),
                ],
                cx,
            ))
            .into_any_element()
    }

    fn picture_size(
        &self,
        title: &'static str,
        section: Section,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let chosen = self.store.read(cx).settings().pictures.size_in(section);
        let store = self.store.clone();
        segments(
            title,
            PictureSize::ALL.map(|size| Choice {
                name: picture_size_name(size),
                accessible_name: format!("{title}: {}", picture_size_name(size)).into(),
                is_chosen: size == chosen,
            }),
            move |index, cx| {
                store.update(cx, |store, cx| {
                    store.change(
                        |Settings { pictures, .. }| {
                            *size_mut(pictures, section) = PictureSize::ALL[index];
                        },
                        cx,
                    );
                });
            },
            cx,
        )
    }
}

fn size_mut(pictures: &mut PictureSettings, section: Section) -> &mut PictureSize {
    match section {
        Section::Body => &mut pictures.body,
        Section::Signature => &mut pictures.signature,
        Section::Comments => &mut pictures.comments,
    }
}

fn picture_size_name(size: PictureSize) -> &'static str {
    match size {
        PictureSize::Normal => "一般",
        PictureSize::Small => "迷你",
        PictureSize::Off => "不開",
    }
}
