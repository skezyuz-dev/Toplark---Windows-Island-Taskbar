//! Tells whether OBS is recording or live from its log file, which needs no plugin or password.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ObsState {
    pub recording: bool,
    pub live: bool,
}
impl ObsState {
    /// Feed new log text, whole lines.
    pub fn read(&mut self, text: &str) {
        for l in text.lines().filter(|l| l.contains("====")) {
            if l.contains("Recording Start") {
                self.recording = true;
            } else if l.contains("Recording Stop") {
                self.recording = false;
            } else if l.contains("Streaming Start") {
                self.live = true;
            } else if l.contains("Streaming Stop") {
                self.live = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follows_the_log() {
        let mut s = ObsState::default();
        s.read("12:00:01.000: ==== Recording Start ===============================================\n12:00:02: Recording Stop button\n");
        assert_eq!(s, ObsState { recording: true, live: false });
        s.read("==== Streaming Start ====\n==== Recording Stop ====\n");
        assert_eq!(s, ObsState { recording: false, live: true });
    }
}
