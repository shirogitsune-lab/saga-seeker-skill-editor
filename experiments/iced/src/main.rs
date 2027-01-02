#![forbid(unsafe_code)]

fn main() -> iced::Result {
    iced::run(update, view)
}

fn update(_: &mut (), _: ()) {}

fn view(_: &()) -> iced::Element<'_, ()> {
    iced::widget::text("Saga & Seeker R0").into()
}
