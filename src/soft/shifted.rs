//! O que a placa desenhou apareceu no lugar certo da janela? Há placas antigas que põem a imagem mais para
//! baixo e para a direita, como se a moldura do sistema ainda existisse: a tela parece boa, mas os cliques erram.
use eframe::egui::{Color32, ColorImage};

/// Pontos que precisam decidir a questão: numa tela de uma cor só não dá para saber.
const ENOUGH: usize = 200;

fn near(a: Color32, b: Color32) -> bool { [(a.r(), b.r()), (a.g(), b.g()), (a.b(), b.b())].iter().all(|(x, y)| x.abs_diff(*y) <= 12) }

/// `drawn` é a foto do que o Ced desenhou e `shown` o que o sistema mostra na janela, do mesmo tamanho.
/// `Some(true)`: aparece deslocado de `by`. `None`: ainda não dá para dizer (outro quadro, tela lisa).
pub fn shifted(drawn: &ColorImage, shown: &ColorImage, by: [usize; 2]) -> Option<bool> {
    let ([w, h], [dx, dy]) = (drawn.size, by);
    if shown.size != drawn.size || by == [0, 0] || dx >= w || dy >= h { return None; }
    let (mut all, mut right, mut moved) = (0, 0, 0);
    for y in dy..h {
        for x in dx..w {
            let (here, before, seen) = (drawn.pixels[y * w + x], drawn.pixels[(y - dy) * w + x - dx], shown.pixels[y * w + x]);
            // onde as duas respostas têm a mesma cor, o ponto não diz nada
            if near(here, before) { continue; }
            all += 1;
            right += usize::from(near(seen, here));
            moved += usize::from(near(seen, before));
        }
    }
    if all < ENOUGH { return None; }
    if moved * 10 >= all * 8 { Some(true) } else if right * 10 >= all * 8 { Some(false) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uma tela com fundo, barra e uns desenhos.
    fn screen() -> ColorImage {
        let mut img = ColorImage::new([320, 200], Color32::from_rgb(10, 20, 15));
        for y in 0..200 { for x in 0..320 {
            if y < 20 { img.pixels[y * 320 + x] = Color32::from_rgb(40, 60, 50); }
            if (x / 9 + y / 7) % 5 == 0 { img.pixels[y * 320 + x] = Color32::from_rgb(60, 250, 140); }
        } }
        img
    }

    fn move_by(img: &ColorImage, dx: usize, dy: usize, left: Color32) -> ColorImage {
        let [w, h] = img.size;
        let mut out = ColorImage::new(img.size, left);
        for y in dy..h { for x in dx..w { out.pixels[y * w + x] = img.pixels[(y - dy) * w + x - dx]; } }
        out
    }

    #[test]
    fn a_picture_out_of_place_is_noticed() {
        let img = screen();
        assert_eq!(shifted(&img, &img, [8, 31]), Some(false));
        // a faixa que sobra pode ser preta ou guardar restos de outro quadro
        for rest in [Color32::BLACK, Color32::from_rgb(60, 250, 140)] { assert_eq!(shifted(&img, &move_by(&img, 8, 31, rest), [8, 31]), Some(true)); }
    }

    #[test]
    fn a_few_different_pixels_do_not_change_the_answer() {
        let (img, mut seen) = (screen(), screen());
        for p in seen.pixels.iter_mut().step_by(15) { *p = Color32::WHITE; }
        assert_eq!(shifted(&img, &seen, [8, 31]), Some(false));
    }

    #[test]
    fn without_certainty_nothing_is_said() {
        let (img, flat) = (screen(), ColorImage::new([320, 200], Color32::BLACK));
        assert_eq!(shifted(&flat, &flat, [8, 31]), None, "tela lisa");
        assert_eq!(shifted(&img, &flat, [8, 31]), None, "a janela ainda não mostrou nada");
        assert_eq!(shifted(&img, &ColorImage::new([10, 10], Color32::BLACK), [8, 31]), None, "mudou de tamanho");
        assert_eq!(shifted(&img, &img, [0, 0]), None, "sem moldura não há de onde vir o erro");
        assert_eq!(shifted(&img, &img, [400, 1]), None);
    }
}
