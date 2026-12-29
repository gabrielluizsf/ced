//! Ritmo das animações: 30 quadros por segundo, e nenhum com a janela minimizada.
use eframe::egui;
use std::time::Duration;

/// O egui desconta do prazo o quadro que ele prevê (para acordar um pouco antes): sem devolver esse tempo,
/// "daqui a 33 ms" vira o dobro de quadros. Os 8 ms restantes são da espera pela tela.
const WAIT: Duration = Duration::from_millis(25);

/// Pede o próximo quadro de uma animação.
pub fn animate(ctx: &egui::Context) {
    let (minimized, predicted) = ctx.input(|i| (i.viewport().minimized == Some(true), i.predicted_dt));
    if !minimized { ctx.request_repaint_after(WAIT + Duration::try_from_secs_f32(predicted).unwrap_or_default().min(WAIT)); }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn delay(minimized: Option<bool>) -> Duration {
        let ctx = egui::Context::default();
        let mut input = egui::RawInput::default();
        input.viewports.entry(egui::ViewportId::ROOT).or_default().minimized = minimized;
        let mut last = Duration::ZERO;
        // os primeiros quadros do egui pedem outro logo em seguida
        for i in 0..5 { input.time = Some(i as f64); last = ctx.run(input.clone(), animate).viewport_output[&egui::ViewportId::ROOT].repaint_delay; }
        last
    }

    #[test]
    fn thirty_frames_a_second_and_none_when_nobody_sees() {
        let d = delay(None);
        assert!(d >= Duration::from_millis(24) && d <= Duration::from_millis(33), "{d:?}");
        assert!(delay(Some(true)) > Duration::from_secs(60));
    }
}
