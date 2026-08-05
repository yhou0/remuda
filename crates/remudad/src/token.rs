use remuda_core::AttachToken;
use std::fs::File;
use std::io::Read;

/// Generates one non-recoverable 256-bit attachment credential from the operating system CSPRNG.
pub(crate) fn generate_attach_token() -> Result<AttachToken, String> {
    let mut bytes = [0_u8; 32];
    File::open("/dev/urandom")
        .and_then(|mut source| source.read_exact(&mut bytes))
        .map_err(|error| format!("operating-system random source unavailable: {error}"))?;
    Ok(AttachToken::from_random_bytes(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_tokens_are_valid_and_not_reused() {
        let first = generate_attach_token().expect("random token");
        let second = generate_attach_token().expect("random token");

        assert_eq!(first.as_str().len(), 64);
        assert_ne!(first.verifier(), second.verifier());
    }
}
