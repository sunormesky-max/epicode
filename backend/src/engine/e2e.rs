//! γ.2 通道层端到端加密 — 意志传导通道的 E2E (§14.2: 默认端本地钥)
//!
//! 解决 R1 风险: "持 key 路径可见意志摘要"。服务端只在 register 时收到公钥,
//! signal description 在传输层加密, 私钥永不离开端侧。
//!
//! 格式 (base64): RSA-OAEP-SHA256(pub, aes_key_32B) || nonce_12B || AES-256-GCM(ct||tag)
//! 算法与 Node crypto 对齐: privateDecrypt(RSA_OAEP_SHA256) + createDecipheriv('aes-256-gcm')

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use crypto_common::rand_core::TryCryptoRng;

const RSA_OAEP_OVERHEAD: usize = 256; // 2048-bit modulus

/// 用端侧公钥(PEM SPKI)加密 payload, 返回 base64 密文; 失败返回 None(调用方降级明文+警告)
pub fn encrypt_for(payload: &[u8], pem_public: &str) -> Result<String, String> {
    encrypt_for_with(payload, pem_public, &mut crypto_common::getrandom::SysRng)
}

/// 同上, 随机源由调用方提供 — `wire_format_is_pinned` 用固定公钥和确定性随机源
/// 钉住线格式: 换 rsa 版本时密文必须原样复现, 端侧按这个格式解。
fn encrypt_for_with<R>(payload: &[u8], pem_public: &str, rng: &mut R) -> Result<String, String>
where
    R: TryCryptoRng + ?Sized,
{
    use rsa::sha2::Sha256;
    use rsa::{pkcs8::DecodePublicKey, Oaep, PublicKey};

    let pub_key = PublicKey::from_public_key_pem(pem_public)
        .map_err(|e| format!("bad e2e pubkey pem: {}", e))?;

    // 1. 随机 AES-256 key + nonce
    let mut aes_key = [0u8; 32];
    let mut nonce = [0u8; 12];
    rng.try_fill_bytes(&mut aes_key)
        .map_err(|e| format!("rng: {}", e))?;
    rng.try_fill_bytes(&mut nonce)
        .map_err(|e| format!("rng: {}", e))?;

    // 2. AES-256-GCM 加密 payload (输出 ct||tag, 与 Node authTag 拼接语义一致)
    use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit};
    let cipher = Aes256Gcm::new_from_slice(&aes_key).map_err(|e| format!("{}", e))?;
    let ct = cipher
        .encrypt(&nonce.into(), payload)
        .map_err(|e| format!("aes encrypt: {}", e))?;

    // 3. RSA-OAEP-SHA256 包 AES key
    let wrapped = pub_key
        .encrypt(rng, Oaep::<Sha256>::new(), &aes_key)
        .map_err(|e| format!("rsa wrap: {}", e))?;

    // 4. 拼装: wrapped || nonce || ct
    let mut out = Vec::with_capacity(RSA_OAEP_OVERHEAD + 12 + ct.len());
    out.extend_from_slice(&wrapped);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    Ok(B64.encode(out))
}

/// 端侧解密 (SDK/adapter 对称实现; 服务端提供此函数供测试自证)
pub fn decrypt_with(payload_b64: &str, pem_private: &str) -> Result<Vec<u8>, String> {
    use rsa::sha2::Sha256;
    use rsa::{pkcs8::DecodePrivateKey, Oaep, PrivateKey};

    let raw = B64.decode(payload_b64).map_err(|e| format!("b64: {}", e))?;
    if raw.len() < RSA_OAEP_OVERHEAD + 12 + 16 {
        return Err("payload too short".into());
    }
    let (wrapped, rest) = raw.split_at(RSA_OAEP_OVERHEAD);
    let (nonce, ct) = rest.split_at(12);

    let priv_key =
        PrivateKey::from_pkcs8_pem(pem_private).map_err(|e| format!("bad e2e privkey: {}", e))?;
    let aes_key = priv_key
        .decrypt(Oaep::<Sha256>::new(), wrapped)
        .map_err(|e| format!("rsa unwrap: {}", e))?;

    use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit};
    let cipher = Aes256Gcm::new_from_slice(&aes_key).map_err(|e| format!("{}", e))?;
    cipher
        .decrypt(nonce.into(), ct)
        .map_err(|e| format!("aes decrypt: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_common::getrandom::SysRng;
    use crypto_common::rand_core::TryRng;
    use rsa::pkcs8::{EncodePrivateKey, EncodePublicKey};
    use rsa::PrivateKey;

    #[test]
    fn roundtrip() {
        let priv_key = PrivateKey::new(&mut SysRng, 2048).unwrap();
        let priv_pem = priv_key
            .to_pkcs8_pem(rsa::pkcs8::LineEnding::LF)
            .unwrap()
            .to_string();
        let pub_pem = priv_key
            .to_public_key()
            .to_public_key_pem(rsa::pkcs8::LineEnding::LF)
            .unwrap();
        let msg = "意志通道加密测试: identity 不可触碰";
        let ct = encrypt_for(msg.as_bytes(), &pub_pem).unwrap();
        let pt = decrypt_with(&ct, &priv_pem).unwrap();
        assert_eq!(pt, msg.as_bytes());
    }

    /// 线格式钉死: 固定公钥 + 确定性随机源 → 固定密文。这个密文已用 Node crypto
    /// (privateDecrypt RSA_PKCS1_OAEP_PADDING/sha256 + AES-256-GCM) 验证可解;
    /// 换 rsa 版本时它必须原样复现, 否则端侧解不开。
    #[test]
    fn wire_format_is_pinned() {
        // 仅为测试生成的 2048 位公钥 (公开)
        const PUBLIC_PEM: &str = "-----BEGIN PUBLIC KEY-----\n\
             MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAhQKd1RWvpgXZVVrujldX\n\
             JUoYhvVZ1rQEzNOyI1LFPl5x94mC4yV2IhR+Y6YQUaQGcL1MmkYcvXCODJCsZtPT\n\
             ygSQdGIerhQLPVBDoriVkLF+dgqWDBCEXeXdwwpkIDKxBuTEIAUMwKXPSLVdX2DR\n\
             oLWFRqVUetaMdhU6svU026ApNaH4gQWyDiX3o3Xvt85iTs1wK2dfWxfIMqTT8NFh\n\
             xjArTZBl+/wHK8WDpachlKO6JcL2JHxpMfexjpSJTRaeGoybuKHI91NPV5IHtnJq\n\
             Qm5C3x03fDvmKPscS0VcuhDy5gRLPzEuXOh374VepgvVQe7vCx9ppnZaPMAWZDi/\n\
             GQIDAQAB\n\
             -----END PUBLIC KEY-----";
        const MESSAGE: &[u8] = b"epicode e2e wire-format vector";
        const PAYLOAD_B64: &str = "EG5EI9bWpBL3DdZs6NVKvwWPT/mgwZ4rBOs4wo6Qu+xrY+ZKMADrJ6B6LVj5fLjHTQlydSna0SAhF/60/pOZxyKWlMaf/JLfCIN+sY79g1KoPc2id7SNUOpc0c+TDE/t3JUd6yNdLrzz0DagGS6s1eVctMmWN3J5Oadd1v/uwVsqgVi2XVIjsc8kSjYd47Sy3ETbmVVCoFwEnWRS/ODXSUVZCPp3+PYetKMXEXez+2gtkPk5ZnB+bOb2FCMyWbG7pOTRlQUfQ6DIzDnRxpw7Fq4Vo1DDp7ZmYjtvaH6X0toXN6EZ35B89BPC8+ICyKAwjsJGhfMpRvs2lmwzrdWMRCAhIiMkJSYnKCkqK7dKzxMD/H8uf04n7rZxhpz9L4Pu6uEXzhqTD2Ym+HMooIKOjbvxTXzw4l2YXI8=";

        // 仅供本测试: 输出固定序列 (0, 1, 2, …) 让密文可复现 — 不是随机源,
        // 生产路径的 encrypt_for 用的是系统随机源
        struct FixedBytes(u8);
        impl TryRng for FixedBytes {
            type Error = std::convert::Infallible;
            fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
                let mut b = [0u8; 4];
                self.try_fill_bytes(&mut b)?;
                Ok(u32::from_ne_bytes(b))
            }
            fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
                let mut b = [0u8; 8];
                self.try_fill_bytes(&mut b)?;
                Ok(u64::from_ne_bytes(b))
            }
            fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), Self::Error> {
                for d in dest.iter_mut() {
                    *d = self.0;
                    self.0 = self.0.wrapping_add(1);
                }
                Ok(())
            }
        }
        impl TryCryptoRng for FixedBytes {}

        let payload = encrypt_for_with(MESSAGE, PUBLIC_PEM, &mut FixedBytes(0)).unwrap();
        assert!(
            payload == PAYLOAD_B64,
            "assertion: the e2e wire format changed; actual payload={payload}"
        );
    }
}
