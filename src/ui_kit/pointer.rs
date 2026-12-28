/// The pointing hand while the pointer is over what a click acts on. A
/// disabled widget is never hovered, so it keeps the arrow.
pub(super) fn hand_on_hover(response: &egui::Response) {
    if response.hovered() {
        response.ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}
