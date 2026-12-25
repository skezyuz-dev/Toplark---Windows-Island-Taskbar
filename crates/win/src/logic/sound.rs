//! The speaker test: a short chime left, then right.

pub fn speaker_test_wav() -> Vec<u8> {
    const RATE: u32 = 44_100;
    let mut pcm: Vec<u8> = vec![];
    for (hz, left) in [(660f32, true), (880., false)] {
        let n = RATE / 2;
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            let fade = (t / 0.01).min(1.) * (-t * 7.).exp();
            let s = ((t * hz * std::f32::consts::TAU).sin() * fade * 0.4 * i16::MAX as f32) as i16;
            for v in [if left { s } else { 0 }, if left { 0 } else { s }] {
                pcm.extend(v.to_le_bytes());
            }
        }
    }
    let mut w = Vec::with_capacity(pcm.len() + 44);
    w.extend(b"RIFF");
    w.extend((pcm.len() as u32 + 36).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend(1u16.to_le_bytes());
    w.extend(2u16.to_le_bytes());
    w.extend(RATE.to_le_bytes());
    w.extend((RATE * 4).to_le_bytes());
    w.extend(4u16.to_le_bytes());
    w.extend(16u16.to_le_bytes());
    w.extend(b"data");
    w.extend((pcm.len() as u32).to_le_bytes());
    w.extend(pcm);
    w
}

#[cfg(test)]
mod tests {
    #[test]
    fn header_matches_the_data() {
        let w = super::speaker_test_wav();
        assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize, w.len() - 8);
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize, w.len() - 44);
        // The right channel is silent in the first half.
        assert!(w[44..w.len() / 2].chunks_exact(4).all(|f| f[2] == 0 && f[3] == 0));
    }
}
