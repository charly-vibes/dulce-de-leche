//! Error types for ddl.

use miette::Diagnostic;
use thiserror::Error;

/// Top-level error type for all ddl operations.
#[derive(Error, Debug, Diagnostic)]
pub enum DdlError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Network error: {0}")]
    Network(#[from] reqwest::Error),

    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("TOML parse error: {0}")]
    Toml(#[from] toml::de::Error),

    #[error("Platform not supported: {0}")]
    UnsupportedPlatform(String),

    #[error("Tool not found: {0}")]
    #[diagnostic(help("Run `ddl status` to see available tools"))]
    ToolNotFound(String),

    #[error("Installation failed: {0}")]
    #[diagnostic(help("Check network connectivity and try again"))]
    InstallFailed(String),

    // Note: no #[diagnostic(help)] on this variant — miette's derive mis-lints
    // named-field variants (unused_assignments false positive); the remedy text
    // is carried by the InstallFailed message built at the fallback site.
    #[error("No release binary for {tool}: {url}")]
    NoReleaseBinary { tool: String, url: String },

    // Note: no #[diagnostic(help)] on this variant — same miette derive
    // mis-lint as NoReleaseBinary; the remedy is spelled out in the message.
    // Note also: this defends against corruption / mismatched re-publish. A
    // release whose checksums.txt itself lists the attacker's digest is not
    // caught — that would require release signing (e.g. sigstore).
    #[error(
        "Checksum verification failed for {tool}: downloaded asset does not match the release checksum (expected sha256 {expected}, got {actual}) — {url}. The download was NOT installed; it may be corrupted or tampered with. Retry, or verify the release manually."
    )]
    ChecksumMismatch {
        tool: String,
        expected: String,
        actual: String,
        url: String,
    },

    // Note: no #[diagnostic(help)] on this variant — same miette derive
    // mis-lint as NoReleaseBinary; the remedy is spelled out in the message.
    // DDL-yts (SEC-03): verification must be *available*, not merely attempted.
    // A release that publishes no usable checksum (missing, malformed, or
    // transport-failed metadata) cannot be authenticated, so the download is
    // rejected before any destination mutation. The only escape is the
    // explicit `DDL_ALLOW_UNVERIFIED_RELEASE=1` authorization.
    #[error(
        "Download rejected for {tool}: no usable checksum verification available ({reason}) — {url}. The download was NOT installed. ddl refuses unverified release downloads by default (DDL-yts); retry later, verify the release manually, or explicitly authorize a legacy-unverified install with DDL_ALLOW_UNVERIFIED_RELEASE=1."
    )]
    ChecksumUnavailable {
        tool: String,
        url: String,
        reason: String,
    },

    #[error("Prerequisite missing: {0}")]
    #[diagnostic(help("Install the prerequisite and try again"))]
    PrerequisiteMissing(String),

    #[error("Incompatible version: {0}")]
    #[diagnostic(help("Try upgrading ddl first"))]
    VersionMismatch(String),

    #[error("Partial failure — some operations completed, some failed")]
    PartialFailure,

    // DDL-ajw: a recorded digest must parse as SHA-256 (64 lowercase hex
    // digits) before it is stored, compared or copied. The genesis
    // DigestError message names the expected algo:hex shape; the text never
    // leaks the genesis type itself.
    #[error("Malformed digest in a lock record: {0}")]
    #[diagnostic(help("Lock digests are SHA-256: exactly 64 lowercase hex digits"))]
    InvalidDigest(String),

    #[error("{0}")]
    Other(String),
}

/// Boundary conversion for genesis::fs errors: genesis types never leak
/// through ddl's public API — the fs primitive's variants map onto the
/// closest ddl equivalents (io → Io, malformed JSON → Serde, a target
/// without a parent directory → Other).
impl From<genesis::fs::FsError> for DdlError {
    fn from(e: genesis::fs::FsError) -> Self {
        match e {
            genesis::fs::FsError::Io(io) => DdlError::Io(io),
            genesis::fs::FsError::Json { source, .. } => DdlError::Serde(source),
            genesis::fs::FsError::NoParent(path) => DdlError::Other(format!(
                "target path {} has no parent directory",
                path.display()
            )),
        }
    }
}

/// Convenience alias for Result types.
pub type Result<T> = std::result::Result<T, DdlError>;
