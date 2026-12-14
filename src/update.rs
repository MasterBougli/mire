//! Mises à jour : demande à GitHub la dernière version publiée de Mire et remplace
//! l'exécutable après avoir vérifié sa somme de contrôle SHA-256.
//!
//! C'est le seul accès réseau de Mire. Il passe par WinHTTP (inclus dans Windows) et
//! n'envoie rien d'autre qu'une requête de lecture vers GitHub.

use crate::i18n::{t, tf};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

/// Dépôt GitHub qui publie les versions.
pub const REPO: &str = "MasterBougli/mire";
const EXE_NAME: &str = "mire.exe";
const SUMS_NAME: &str = "SHA256SUMS.txt";
/// Taille maximale acceptée pour un téléchargement.
const MAX_SIZE: usize = 64 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    /// Version sans le « v » (ex. 1.2.0).
    pub version: String,
    /// Page de la version sur GitHub (nouveautés).
    pub page: String,
    pub exe_url: String,
    pub sums_url: String,
    /// Texte de la page de la version (les nouveautés y figurent).
    pub notes: String,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// `candidate` est-elle plus récente que `current` ? (versions « 1.2.3 »)
pub fn is_newer(candidate: &str, current: &str) -> bool {
    let parse = |v: &str| -> Vec<u64> {
        v.trim()
            .trim_start_matches(['v', 'V'])
            .split(['.', '-', '+'])
            .take(3)
            .map(|n| n.parse().unwrap_or(0))
            .collect()
    };
    let (a, b) = (parse(candidate), parse(current));
    (0..3)
        .map(|i| a.get(i).copied().unwrap_or(0))
        .cmp((0..3).map(|i| b.get(i).copied().unwrap_or(0)))
        == std::cmp::Ordering::Greater
}

/// Dernière version publiée sur GitHub.
pub fn latest() -> Result<Release, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let body = http_get(&url, &["Accept: application/vnd.github+json"])?;
    parse_release(&body)
}

fn parse_release(body: &[u8]) -> Result<Release, String> {
    let v: serde_json::Value =
        serde_json::from_slice(body).map_err(|_| t("réponse de GitHub illisible").to_string())?;
    let tag = v["tag_name"]
        .as_str()
        .ok_or(t("aucune version publiée pour l'instant"))?;
    let asset = |name: &str| -> Option<String> {
        v["assets"].as_array()?.iter().find_map(|a| {
            (a["name"].as_str()? == name)
                .then(|| a["browser_download_url"].as_str().map(String::from))?
        })
    };
    Ok(Release {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        page: v["html_url"].as_str().unwrap_or_default().to_string(),
        exe_url: asset(EXE_NAME).ok_or(t("la version publiée ne contient pas mire.exe"))?,
        sums_url: asset(SUMS_NAME)
            .ok_or(t("la version publiée ne contient pas de somme de contrôle"))?,
        notes: v["body"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .take(8000)
            .collect(),
    })
}

/// Y a-t-il une version plus récente que celle-ci ? `Ok(None)` si Mire est à jour.
pub fn newer_release() -> Result<Option<Release>, String> {
    let rel = latest()?;
    Ok(is_newer(&rel.version, current_version()).then_some(rel))
}

/// Télécharge la version, vérifie sa somme de contrôle et remplace `exe`.
/// L'ancien fichier est gardé à côté (`mire.exe.old`) puis effacé au prochain lancement.
pub fn install(rel: &Release, exe: &Path) -> Result<(), String> {
    let bytes = http_get(&rel.exe_url, &[])?;
    let sums = String::from_utf8_lossy(&http_get(&rel.sums_url, &[])?).into_owned();
    let expected = sums
        .lines()
        .find_map(|l| {
            let mut it = l.split_whitespace();
            let hash = it.next()?;
            let name = it.next()?.trim_start_matches('*');
            (name == EXE_NAME).then(|| hash.to_ascii_lowercase())
        })
        .ok_or(t("somme de contrôle de mire.exe introuvable"))?;
    if hex(&sha256(&bytes)?) != expected {
        return Err(t("le fichier téléchargé est abîmé (somme de contrôle différente)").into());
    }
    if !bytes.starts_with(b"MZ") {
        return Err(t("le fichier téléchargé n'est pas un programme Windows").into());
    }

    let new = with_suffix(exe, ".new");
    let old = with_suffix(exe, ".old");
    std::fs::write(&new, &bytes).map_err(|e| denied(e, exe))?;
    let _ = std::fs::remove_file(&old);
    // Windows permet de renommer un programme en cours d'exécution, pas de l'écraser.
    if let Err(e) = std::fs::rename(exe, &old) {
        let _ = std::fs::remove_file(&new);
        return Err(denied(e, exe));
    }
    if let Err(e) = std::fs::rename(&new, exe) {
        let _ = std::fs::rename(&old, exe);
        let _ = std::fs::remove_file(&new);
        return Err(denied(e, exe));
    }
    Ok(())
}

fn denied(e: std::io::Error, exe: &Path) -> String {
    let dir = exe
        .parent()
        .map(|d| d.display().to_string())
        .unwrap_or_default();
    tf(
        "impossible de remplacer mire.exe dans « {} » ({})",
        &[&dir, &e],
    )
}

fn with_suffix(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// Efface l'ancien exécutable laissé par une mise à jour.
pub fn cleanup_old() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(with_suffix(&exe, ".old"));
        let _ = std::fs::remove_file(with_suffix(&exe, ".new"));
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 avec la bibliothèque de chiffrement de Windows.
fn sha256(data: &[u8]) -> Result<[u8; 32], String> {
    let mut out = [0u8; 32];
    let status = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            null(),
            0,
            data.as_ptr(),
            data.len() as u32,
            out.as_mut_ptr(),
            out.len() as u32,
        )
    };
    if status != 0 {
        return Err(tf(
            "calcul de la somme de contrôle impossible ({})",
            &[&format!("0x{status:08X}")],
        ));
    }
    Ok(out)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Ferme un handle WinHTTP à la fin de la portée.
struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn last_error(what: &str) -> String {
    let code = unsafe { windows_sys::Win32::Foundation::GetLastError() };
    match code {
        12007 => t("pas de connexion à Internet (serveur introuvable)").into(),
        12002 => t("GitHub ne répond pas (délai dépassé)").into(),
        12029 | 12030 => t("connexion à GitHub impossible").into(),
        _ => tf("{} : erreur réseau {}", &[&what, &code]),
    }
}

/// Requête GET (http ou https) ; suit les redirections. Renvoie le corps de la réponse.
fn http_get(url: &str, headers: &[&str]) -> Result<Vec<u8>, String> {
    let url_w = wide(url);
    unsafe {
        let mut uc: URL_COMPONENTS = std::mem::zeroed();
        uc.dwStructSize = std::mem::size_of::<URL_COMPONENTS>() as u32;
        uc.dwHostNameLength = u32::MAX;
        uc.dwUrlPathLength = u32::MAX;
        uc.dwExtraInfoLength = u32::MAX;
        if WinHttpCrackUrl(url_w.as_ptr(), 0, 0, &mut uc) == 0 {
            return Err(tf("adresse invalide : {}", &[&url]));
        }
        let part = |p: *mut u16, n: u32| -> Vec<u16> {
            let mut v = std::slice::from_raw_parts(p, n as usize).to_vec();
            v.push(0);
            v
        };
        let host = part(uc.lpszHostName, uc.dwHostNameLength);
        let mut path =
            std::slice::from_raw_parts(uc.lpszUrlPath, uc.dwUrlPathLength as usize).to_vec();
        if !uc.lpszExtraInfo.is_null() {
            path.extend_from_slice(std::slice::from_raw_parts(
                uc.lpszExtraInfo,
                uc.dwExtraInfoLength as usize,
            ));
        }
        if path.is_empty() {
            path.push(b'/' as u16);
        }
        path.push(0);
        let secure = uc.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS;

        let agent = wide(&format!("Mire/{}", current_version()));
        let session = Handle(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ));
        if session.0.is_null() {
            return Err(last_error(t("ouverture de la connexion")));
        }
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000);
        let connect = Handle(WinHttpConnect(session.0, host.as_ptr(), uc.nPort, 0));
        if connect.0.is_null() {
            return Err(last_error("connexion"));
        }
        let verb = wide("GET");
        let request = Handle(WinHttpOpenRequest(
            connect.0,
            verb.as_ptr(),
            path.as_ptr(),
            null(),
            null(),
            null(),
            if secure { WINHTTP_FLAG_SECURE } else { 0 },
        ));
        if request.0.is_null() {
            return Err(last_error(t("requête")));
        }
        let extra = wide(&headers.join("\r\n"));
        let (hdr, hdr_len) = if headers.is_empty() {
            (null(), 0)
        } else {
            (extra.as_ptr(), (extra.len() - 1) as u32)
        };
        if WinHttpSendRequest(request.0, hdr, hdr_len, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, null_mut()) == 0
        {
            return Err(last_error(t("téléchargement")));
        }

        let mut status: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            &mut status as *mut u32 as *mut c_void,
            &mut size,
            null_mut(),
        );
        match status {
            200 => {}
            404 => return Err(t("aucune version publiée pour l'instant").into()),
            403 | 429 => {
                return Err(t("GitHub limite les demandes, réessaie dans une heure").into());
            }
            s => return Err(tf("réponse inattendue de GitHub ({})", &[&s])),
        }

        let mut body = Vec::new();
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(request.0, &mut avail) == 0 {
                return Err(last_error("lecture"));
            }
            if avail == 0 {
                break;
            }
            if body.len() + avail as usize > MAX_SIZE {
                return Err(t("fichier trop gros").into());
            }
            let start = body.len();
            body.resize(start + avail as usize, 0);
            let mut read: u32 = 0;
            if WinHttpReadData(
                request.0,
                body[start..].as_mut_ptr() as *mut c_void,
                avail,
                &mut read,
            ) == 0
            {
                return Err(last_error("lecture"));
            }
            body.truncate(start + read as usize);
        }
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn versions_compare_numerically() {
        assert!(is_newer("1.10.0", "1.9.3"));
        assert!(is_newer("v1.2.0", "1.1.0"));
        assert!(is_newer("2", "1.9.9"));
        assert!(!is_newer("1.1.0", "1.1.0"));
        assert!(!is_newer("1.0.9", "1.1.0"));
    }

    #[test]
    fn sha256_matches_the_reference() {
        assert_eq!(
            hex(&sha256(b"abc").unwrap()),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn release_json_is_read() {
        let json = br#"{"tag_name":"v1.2.0","html_url":"https://example.org/r","body":"<!-- mire:fr -->\n- Une nouveaut\u00e9\n<!-- mire:en -->",
            "assets":[{"name":"mire.exe","browser_download_url":"https://example.org/mire.exe"},
                      {"name":"SHA256SUMS.txt","browser_download_url":"https://example.org/s"}]}"#;
        let r = parse_release(json).unwrap();
        assert_eq!(r.version, "1.2.0");
        assert_eq!(r.exe_url, "https://example.org/mire.exe");
        assert_eq!(
            crate::changelog::from_release_notes(&r.notes, false),
            vec!["Une nouveauté"]
        );
        assert!(parse_release(br#"{"tag_name":"v1","assets":[]}"#).is_err());
    }

    /// Petit serveur HTTP local qui sert des fichiers fixes, le temps du test.
    fn serve(files: Vec<(&'static str, Vec<u8>)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                let found = files.iter().find(|(p, _)| *p == path);
                let (status, body) = match found {
                    Some((_, b)) => ("200 OK", b.clone()),
                    None => ("404 Not Found", Vec::new()),
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn install_checks_the_download_and_swaps_the_file() {
        let new_exe = b"MZ nouvelle version".to_vec();
        let sum = hex(&sha256(&new_exe).unwrap());
        let base = serve(vec![
            ("/mire.exe", new_exe.clone()),
            ("/SHA256SUMS.txt", format!("{sum}  mire.exe\n").into_bytes()),
            ("/bad.txt", "0000  mire.exe\n".as_bytes().to_vec()),
        ]);
        let dir = std::env::temp_dir().join(format!("mire_update_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("mire.exe");
        std::fs::write(&exe, b"MZ ancienne version").unwrap();

        // Somme de contrôle fausse : rien ne bouge.
        let bad = Release {
            version: "9.9.9".into(),
            page: String::new(),
            exe_url: format!("{base}/mire.exe"),
            sums_url: format!("{base}/bad.txt"),
            notes: String::new(),
        };
        assert!(install(&bad, &exe).is_err());
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ ancienne version");

        let good = Release {
            sums_url: format!("{base}/SHA256SUMS.txt"),
            ..bad
        };
        install(&good, &exe).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), new_exe);
        assert_eq!(
            std::fs::read(with_suffix(&exe, ".old")).unwrap(),
            b"MZ ancienne version"
        );
        assert!(http_get(&format!("{base}/absent"), &[]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Télécharge pour de vrai la dernière version publiée : `cargo test real_github -- --ignored`.
    #[test]
    #[ignore = "utilise Internet"]
    fn real_github_release_installs() {
        let rel = latest().unwrap();
        assert!(rel.exe_url.starts_with("https://"));
        let dir = std::env::temp_dir().join(format!("mire_real_update_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("mire.exe");
        std::fs::write(&exe, b"MZ ancienne version").unwrap();
        install(&rel, &exe).unwrap();
        let data = std::fs::read(&exe).unwrap();
        assert!(data.len() > 1_000_000 && data.starts_with(b"MZ"));
        println!("version {} installée ({} octets)", rel.version, data.len());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
