use crate::{
    commands::{idle, work, AppState},
    models::{new_id, AppResult},
    package,
};
use reqwest::{
    blocking::{Client, RequestBuilder, Response},
    redirect::Policy,
    Method, Url,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    ptr::{null, null_mut},
    time::Duration,
};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    },
};

#[derive(Serialize, Deserialize)]
pub(crate) struct Profile {
    server: String,
    root: String,
    name: String,
    username: String,
    password: String,
}

// DPAPI binds the profile to this Windows account. Keep it outside the data package.
fn dpapi(mut data: Vec<u8>, encrypt: bool) -> AppResult<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len().try_into().map_err(|_| "同步配置过大")?,
        pbData: data.as_mut_ptr(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let flags = CRYPTPROTECT_UI_FORBIDDEN;
        let ok = if encrypt {
            CryptProtectData(&input, null(), null(), null(), null(), flags, &mut output)
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                flags,
                &mut output,
            )
        };
        if ok == 0 {
            return Err("无法使用当前 Windows 账户加解密同步配置，请重新填写并保存。".into());
        }
        let data = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(data)
    }
}

impl Profile {
    fn load(path: &Path) -> AppResult<Self> {
        let data = fs::read(path).map_err(|e| e.to_string())?;
        serde_json::from_slice(&dpapi(data, false)?)
            .map_err(|_| "同步配置损坏，请重新保存。".into())
    }

    fn save(&self, path: &Path) -> AppResult<()> {
        let data = dpapi(serde_json::to_vec(self).map_err(|e| e.to_string())?, true)?;
        let mut temp =
            tempfile::NamedTempFile::new_in(path.parent().unwrap()).map_err(|e| e.to_string())?;
        temp.write_all(&data).map_err(|e| e.to_string())?;
        temp.persist(path).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn resolve(&mut self, path: &Path) -> AppResult<Url> {
        let url = Url::parse(&self.server).map_err(|_| "服务器地址无效")?;
        if url.scheme() != "https"
            && !(url.scheme() == "http" && url.host_str() == Some("127.0.0.1"))
        {
            return Err("请使用 HTTPS 服务器地址。".into());
        }
        if !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err("服务器地址中不能包含账号、密码、查询参数或片段。".into());
        }
        for part in self
            .root
            .trim_matches('/')
            .split('/')
            .chain([self.name.as_str()])
        {
            if matches!(part.trim(), "" | "." | "..")
                || part.contains(['/', '\\', ':', '?', '#', '%'])
                || part.chars().any(char::is_control)
            {
                return Err(
                    "远程根目录或同步配置名无效。目录层级用 / 分隔，配置名不能包含路径。".into(),
                );
            }
        }
        if self.username.is_empty() || self.username.contains(':') {
            return Err("请填写有效的 WebDAV 账号。".into());
        }
        if self.password.is_empty() {
            let saved = Self::load(path).map_err(|_| "请填写 WebDAV 密码。")?;
            if self.server != saved.server || self.username != saved.username {
                return Err("服务器或账号已变更，请重新填写密码。".into());
            }
            self.password = saved.password;
        }
        Ok(url)
    }
}

fn network_error(e: reqwest::Error) -> String {
    format!(
        "WebDAV 连接失败，请检查地址、网络和证书。{}",
        e.without_url()
    )
}

fn send(request: RequestBuilder, accepted: &[u16]) -> AppResult<Response> {
    let response = request.send().map_err(network_error)?;
    let status = response.status().as_u16();
    if accepted.contains(&status) {
        return Ok(response);
    }
    let advice = match status {
        301..=399 => "请填写重定向后的完整 WebDAV 地址",
        401 | 403 => "请检查账号、应用密码与访问权限",
        404 | 409 => "请检查服务器地址、远程目录和备份名称",
        413 | 507 => "文件超出服务器限制或空间不足",
        _ => "请检查服务器是否支持此 WebDAV 操作",
    };
    Err(format!("WebDAV 返回 HTTP {status}，{advice}。"))
}

struct Remote {
    profile: Profile,
    client: Client,
    base: Url,
}

impl Remote {
    fn request(&self, method: &str, url: Url) -> RequestBuilder {
        self.client
            .request(Method::from_bytes(method.as_bytes()).unwrap(), url)
            .basic_auth(&self.profile.username, Some(&self.profile.password))
    }

    fn test(&self) -> AppResult<()> {
        send(
            self.request("PROPFIND", self.base.clone())
                .timeout(Duration::from_secs(20))
                .header("Depth", "0"),
            &[207],
        )?;
        Ok(())
    }

    fn target(&self, create: bool) -> AppResult<Url> {
        let mut url = self.base.clone();
        for part in self.profile.root.trim_matches('/').split('/') {
            url.path_segments_mut()
                .unwrap()
                .pop_if_empty()
                .push(part)
                .push("");
            if create {
                send(self.request("MKCOL", url.clone()), &[201, 405])?;
            }
        }
        url.path_segments_mut()
            .unwrap()
            .pop_if_empty()
            .push(&format!("{}.zip", self.profile.name));
        Ok(url)
    }

    fn upload(&self, path: &Path) -> AppResult<()> {
        let target = self.target(true)?;
        // A failed PUT must not truncate the last good backup.
        let temp = target
            .join(&format!("upload-{}.zip", new_id()))
            .map_err(|e| e.to_string())?;
        let file = File::open(path).map_err(|e| e.to_string())?;
        let result = send(
            self.request("PUT", temp.clone())
                .header("Content-Type", "application/zip")
                .body(file),
            &[200, 201, 204],
        )
        .and_then(|_| {
            send(
                self.request("MOVE", temp.clone())
                    .header("Destination", target.as_str())
                    .header("Overwrite", "T"),
                &[201, 204],
            )
        });
        if let Err(e) = result {
            let _ = self.request("DELETE", temp).send();
            return Err(e);
        }
        Ok(())
    }

    fn download(&self, path: &Path) -> AppResult<()> {
        let response = send(self.request("GET", self.target(false)?), &[200])?;
        let limit = 100 * 1024 * 1024 * 1024u64;
        if response.content_length().is_some_and(|len| len > limit) {
            return Err("远程数据包超过 100 GiB。".into());
        }
        let mut out = File::create(path).map_err(|e| e.to_string())?;
        if std::io::copy(&mut response.take(limit + 1), &mut out).map_err(|e| e.to_string())?
            > limit
        {
            return Err("远程数据包超过 100 GiB。".into());
        }
        Ok(())
    }
}

#[tauri::command]
pub(crate) async fn webdav_sync(
    app: AppHandle,
    state: State<'_, AppState>,
    action: String,
    profile: Option<Profile>,
) -> AppResult<Value> {
    let state = state.inner().clone();
    work(move || {
        let config = state.store.root.join("webdav.dat");
        if action == "load" {
            if !config.exists() {
                return Ok(Value::Null);
            }
            let mut saved = Profile::load(&config)?;
            saved.password.clear();
            return Ok(json!(saved));
        }
        if action == "clear" {
            if config.exists() {
                fs::remove_file(config).map_err(|e| e.to_string())?;
            }
            return Ok(Value::Null);
        }
        let mut profile = profile.ok_or("缺少同步配置")?;
        let base = profile.resolve(&config)?;
        if action == "save" {
            profile.save(&config)?;
            return Ok(Value::Null);
        }
        let client = Client::builder()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(600))
            .build()
            .map_err(network_error)?;
        let remote = Remote { profile, base, client };
        if action == "test" {
            remote.test()?;
            return Ok(Value::Null);
        }
        let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = temp.path().join("backup.zip");
        let message = match action.as_str() {
            "upload" => "上传将覆盖同名远程备份。完整数据包未经加密，包含脚本、标签、原始文件、环境、历史日志及本地备份，可能包含敏感信息。请确认服务器可信。",
            "download" => {
                remote.download(&path)?;
                "恢复将替换当前脚本库、设置、环境和运行历史。应用将先自动备份当前数据。请仅恢复可信来源的备份。"
            }
            _ => return Err("未知同步操作".into()),
        };
        if !app.dialog()
            .message(format!("{message}\n\n{}\n\n是否继续？", remote.target(false)?))
            .title("WebDAV 同步")
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::OkCancel)
            .blocking_show()
        {
            return Err("已取消同步。".into());
        }
        // Hold the workspace lock only for the local snapshot / restore, never during network I/O.
        let result = {
            let _gate = state.gate.lock().map_err(|e| e.to_string())?;
            idle(&state)?;
            if state.runtimes.has_mutation_lock()? {
                return Err("请先完成未决安装复检".into());
            }
            if action == "download" {
                return package::import(&state.store, &path);
            }
            package::export(&state.store, &path)?
        };
        remote.upload(&path)?;
        Ok(result)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{library, storage::Store};
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
        thread,
    };

    fn profile() -> Profile {
        Profile {
            server: "https://dav.jianguoyun.com/dav/".into(),
            root: "r-scripto-box".into(),
            name: "default".into(),
            username: "u".into(),
            password: "p".into(),
        }
    }

    #[test]
    fn encrypted_credentials_are_bound_to_original_account_and_server() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("webdav.dat");
        let mut config = profile();
        config.password = "a-private-password".into();
        config.save(&path).unwrap();
        assert!(!String::from_utf8_lossy(&fs::read(&path).unwrap()).contains(&config.password));
        config.password.clear();
        config.resolve(&path).unwrap();
        assert_eq!(config.password, "a-private-password");
        config.password.clear();
        config.username = "other".into();
        assert!(config.resolve(&path).is_err());
        config.username = "u".into();
        config.server = "https://other.invalid/dav/".into();
        assert!(config.resolve(&path).is_err());
    }

    #[test]
    fn rejects_unsafe_paths_and_cleartext_servers() {
        let path = Path::new("unused");
        for name in ["", ".", "foo/bar", "../outside", r"x\y", "%2e%2e"] {
            assert!(Profile {
                name: name.into(),
                ..profile()
            }
            .resolve(path)
            .is_err());
        }
        for server in [
            "file:///tmp/",
            "http://example.org/",
            "https://u:p@example.org/",
        ] {
            assert!(Profile {
                server: server.into(),
                ..profile()
            }
            .resolve(path)
            .is_err());
        }
        let mut config = profile();
        config.root = "a/../b".into();
        assert!(config.resolve(path).is_err());
    }

    #[test]
    fn webdav_roundtrip_preserves_scripts_and_tags() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut profile = profile();
        profile.server = format!("http://{}/dav/", listener.local_addr().unwrap());
        profile.root = "archive/r s".into();
        let server = thread::spawn(move || {
            let mut zip = Vec::new();
            let mut temp = String::new();
            for (method, status) in [
                ("PROPFIND", 207),
                ("MKCOL", 405),
                ("MKCOL", 201),
                ("PUT", 201),
                ("MOVE", 204),
                ("GET", 200),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(&stream);
                let headers: Vec<String> = reader
                    .by_ref()
                    .lines()
                    .map(Result::unwrap)
                    .take_while(|line| !line.is_empty())
                    .collect();
                let mut request = headers[0].split_whitespace();
                assert_eq!(request.next(), Some(method));
                let path = request.next().unwrap();
                let header = |name: &str| {
                    headers
                        .iter()
                        .filter_map(|s| s.split_once(": "))
                        .find(|(k, _)| k.eq_ignore_ascii_case(name))
                        .unwrap()
                        .1
                };
                assert_eq!(header("authorization"), "Basic dTpw");
                let target = "/dav/archive/r%20s/default.zip";
                match method {
                    "PROPFIND" => assert_eq!(path, "/dav/"),
                    "MKCOL" if status == 405 => assert_eq!(path, "/dav/archive/"),
                    "MKCOL" => assert_eq!(path, "/dav/archive/r%20s/"),
                    "PUT" => {
                        assert!(path.starts_with("/dav/archive/r%20s/upload-"));
                        temp = path.to_owned();
                        zip.resize(header("content-length").parse().unwrap(), 0);
                        reader.read_exact(&mut zip).unwrap();
                    }
                    "MOVE" => {
                        assert_eq!(path, temp);
                        assert!(header("destination").ends_with(target));
                        assert_eq!(header("overwrite"), "T");
                    }
                    "GET" => assert_eq!(path, target),
                    _ => unreachable!(),
                }
                let body = if method == "GET" { zip.as_slice() } else { &[] };
                write!(
                    stream,
                    "HTTP/1.1 {status} Status\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .unwrap();
                stream.write_all(body).unwrap();
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let base = profile.resolve(dir.path()).unwrap();
        let remote = Remote {
            profile,
            base,
            client: Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(5))
                .build()
                .unwrap(),
        };
        let first = Store::open(dir.path().join("first")).unwrap();
        let source = dir.path().join("task.cmd");
        fs::write(&source, b"@echo hello").unwrap();
        library::add(&first, vec![source.to_string_lossy().into()]).unwrap();
        let mut script = first.load_scripts().unwrap().remove(0);
        script.tags = vec!["工作".into(), "tools".into()];
        first.save_script(&script).unwrap();
        let exported = dir.path().join("export.zip");
        let downloaded = dir.path().join("download.zip");
        package::export(&first, &exported).unwrap();
        remote.test().unwrap();
        remote.upload(&exported).unwrap();
        remote.download(&downloaded).unwrap();
        server.join().unwrap();
        let second = Store::open(dir.path().join("second")).unwrap();
        package::import(&second, &downloaded).unwrap();
        let restored = second.load_scripts().unwrap().remove(0);
        assert_eq!(script.tags, restored.tags);
        assert_eq!(fs::read(restored.path).unwrap(), b"@echo hello");
    }
}
