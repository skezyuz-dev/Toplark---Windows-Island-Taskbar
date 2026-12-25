//! Hands Windows' per-user encryption (DPAPI) to the services: clipboard history and the token of
//! Claude Code's hooks can only be read by this Windows account.
pub struct Dpapi;

impl toplark_services::Protect for Dpapi {
    fn seal(&self, plain: &[u8]) -> Option<Vec<u8>> {
        toplark_win::protect(plain)
    }
    fn open(&self, sealed: &[u8]) -> Option<Vec<u8>> {
        toplark_win::unprotect(sealed)
    }
}
impl toplark_claude::Protect for Dpapi {
    fn seal(&self, plain: &[u8]) -> Option<Vec<u8>> {
        toplark_win::protect(plain)
    }
    fn open(&self, sealed: &[u8]) -> Option<Vec<u8>> {
        toplark_win::unprotect(sealed)
    }
}
