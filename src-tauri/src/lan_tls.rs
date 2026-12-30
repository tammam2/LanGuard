use anyhow::{anyhow, Result};
use rcgen::{CertificateParams, KeyPair, PKCS_ECDSA_P256_SHA256};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, CryptoProvider};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, Error as TlsError, ServerConfig, SignatureScheme};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::Arc;

pub const TLS_DROP_PORT: u16 = 45460;

#[derive(Debug, Clone)]
pub struct TlsIdentity {
    pub cert_der: Vec<u8>,
    pub key_der: Vec<u8>,
    pub fingerprint: String,
    pub pairing_code: String,
}

fn identity_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("LanGuard")
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

pub fn pairing_code_from_cert(cert_der: &[u8]) -> String {
    let digest = Sha256::digest(cert_der);
    let val = u16::from_be_bytes([digest[0], digest[1]]) % 10_000;
    format!("{:04}", val)
}

fn build_identity(cert_der: Vec<u8>, key_der: Vec<u8>) -> TlsIdentity {
    let fingerprint = sha256_hex(&cert_der);
    let pairing_code = pairing_code_from_cert(&cert_der);
    TlsIdentity {
        cert_der,
        key_der,
        fingerprint,
        pairing_code,
    }
}

fn ring_provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

pub fn build_server_config(id: &TlsIdentity) -> Result<Arc<ServerConfig>> {
    let cert = CertificateDer::from(id.cert_der.clone());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(id.key_der.clone()));
    let cfg = ServerConfig::builder_with_provider(ring_provider())
        .with_safe_default_protocol_versions()
        .map_err(|e| anyhow!("TLS protocol config error: {}", e))?
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .map_err(|e| anyhow!("TLS server cert error: {}", e))?;
    Ok(Arc::new(cfg))
}

pub fn load_or_create_identity() -> Result<TlsIdentity> {
    let dir = identity_dir();
    let cert_path = dir.join("tls_cert.der");
    let key_path = dir.join("tls_key.der");

    if cert_path.is_file() && key_path.is_file() {
        if let (Ok(cert_der), Ok(key_der)) = (std::fs::read(&cert_path), std::fs::read(&key_path)) {
            if !cert_der.is_empty() && !key_der.is_empty() {
                let candidate = build_identity(cert_der, key_der);
                if build_server_config(&candidate).is_ok() {
                    return Ok(candidate);
                }
            }
        }
    }

    let key_pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)
        .map_err(|e| anyhow!("ECDSA P-256 key generation failed: {}", e))?;
    let params = CertificateParams::new(vec!["languard.local".to_string()])
        .map_err(|e| anyhow!("TLS cert params failed: {}", e))?;
    let cert = params
        .self_signed(&key_pair)
        .map_err(|e| anyhow!("TLS self-signed cert generation failed: {}", e))?;

    let cert_der = cert.der().to_vec();
    let key_der = key_pair.serialize_der();

    std::fs::create_dir_all(&dir)?;
    std::fs::write(&cert_path, &cert_der)?;
    std::fs::write(&key_path, &key_der)?;

    Ok(build_identity(cert_der, key_der))
}

#[derive(Debug)]
struct PinnedCertVerifier {
    expected_fingerprint: Option<String>,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for PinnedCertVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, TlsError> {
        if end_entity.as_ref().is_empty() {
            return Err(TlsError::General("Empty peer TLS certificate".into()));
        }
        if let Some(ref expected) = self.expected_fingerprint {
            let actual = sha256_hex(end_entity.as_ref());
            if !actual.eq_ignore_ascii_case(expected.trim()) {
                return Err(TlsError::General(
                    "Peer TLS certificate fingerprint mismatch".into(),
                ));
            }
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, TlsError> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, TlsError> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

pub fn build_client_config(expected_fingerprint: Option<&str>) -> Result<Arc<ClientConfig>> {
    let provider = ring_provider();
    let verifier = Arc::new(PinnedCertVerifier {
        expected_fingerprint: expected_fingerprint
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty()),
        provider: provider.clone(),
    });
    let cfg = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| anyhow!("TLS client protocol config error: {}", e))?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    Ok(Arc::new(cfg))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_and_pairing_code_format() {
        let sample = b"languard-test-cert-der";
        let fp = sha256_hex(sample);
        assert_eq!(fp.len(), 64);
        assert!(fp.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        let code = pairing_code_from_cert(sample);
        assert_eq!(code.len(), 4);
        assert!(code.chars().all(|c| c.is_ascii_digit()));
    }
}
