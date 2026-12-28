//! Más rápido sin cambiarle el tono. La voz se corta en pedazos y se los pega un poco más juntos, buscando cada vez el lugar donde la onda calza con lo que venía sonando.
use std::collections::VecDeque;

/// Lo que se pisan un pedazo y el que sigue: quince milésimas, a 24 kHz.
const MEDIO: usize = 360;
/// Hasta dónde se busca que calce, para cada lado.
const BUSCA: usize = 192;

pub struct Estira {
    ritmo: f64,
    entra: Vec<f32>,
    /// Desde dónde sale el próximo pedazo, si no hubiera que calzar nada.
    toca: f64,
    /// Cómo seguía el último.
    seguia: Vec<f32>,
}

impl Estira {
    pub fn nuevo(ritmo: f64) -> Estira {
        Estira { ritmo, entra: vec![], toca: 0., seguia: vec![] }
    }

    /// Le entra sonido y sale lo que ya se puede. `fin`: no viene más.
    pub fn pasar(&mut self, son: impl Iterator<Item = f32>, fin: bool, sale: &mut VecDeque<f32>) {
        self.entra.extend(son);
        let largo = self.entra.len();
        if fin {
            self.entra.resize(largo + BUSCA + 2 * MEDIO, 0.);
        }
        loop {
            let t = self.toca as usize;
            if t + BUSCA + 2 * MEDIO > self.entra.len() || fin && t >= largo {
                break;
            }
            let de = if self.seguia.is_empty() { t } else { self.calza(t) };
            for i in 0..MEDIO {
                let x = self.entra[de + i];
                let sube = 0.5 - 0.5 * ((i as f32 + 0.5) / MEDIO as f32 * std::f32::consts::PI).cos();
                sale.push_back(self.seguia.get(i).map_or(x, |a| a + (x - a) * sube));
            }
            self.seguia = self.entra[de + MEDIO..de + 2 * MEDIO].to_vec();
            self.toca += MEDIO as f64 * self.ritmo;
        }
        let ya = (self.toca as usize).saturating_sub(BUSCA).min(self.entra.len());
        self.entra.drain(..ya);
        self.toca -= ya as f64;
    }

    /// Dónde se parece más a como seguía. Primero de a cuatro, y después alrededor del mejor.
    fn calza(&self, t: usize) -> usize {
        let parecido = |de: usize, paso: usize| {
            let (mut xy, mut yy) = (0f32, 1e-6f32);
            for i in (0..MEDIO).step_by(paso) {
                let y = self.entra[de + i];
                xy += self.seguia[i] * y;
                yy += y * y;
            }
            xy / yy.sqrt()
        };
        let mejor = |lugares: &mut dyn Iterator<Item = usize>, paso| lugares.map(|k| (k, parecido(k, paso))).fold((t, f32::MIN), |a, b| if b.1 > a.1 { b } else { a }).0;
        let k = mejor(&mut (t.saturating_sub(BUSCA)..=t + BUSCA).step_by(4), 4);
        mejor(&mut (k.saturating_sub(3).max(t.saturating_sub(BUSCA))..=(k + 3).min(t + BUSCA)), 1)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    /// Una nota de 200 Hz tiene que durar menos y seguir siendo de 200 Hz.
    #[test]
    fn el_mismo_tono_en_menos_tiempo() {
        let nota: Vec<f32> = (0..48000).map(|i| (i as f32 * 200. / 24000. * std::f32::consts::TAU).sin() * 0.5).collect();
        let (mut e, mut sale) = (Estira::nuevo(1.12), VecDeque::new());
        for p in nota.chunks(1000) {
            e.pasar(p.iter().copied(), false, &mut sale);
        }
        e.pasar(std::iter::empty(), true, &mut sale);
        assert!((sale.len() as f32 / 48000. - 1. / 1.12).abs() < 0.02, "{}", sale.len());
        let s: Vec<f32> = sale.into_iter().take(40000).collect();
        let cruza = s.windows(2).filter(|w| w[0] <= 0. && w[1] > 0.).count() as f32 / (s.len() as f32 / 24000.);
        assert!((cruza - 200.).abs() < 2., "{cruza}");
        assert!(s[1000..39000].windows(2).all(|w| (w[1] - w[0]).abs() < 0.05)); // sin saltos
    }
}
