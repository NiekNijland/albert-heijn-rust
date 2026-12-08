//! The curl-impersonate fetcher against a fake binary (a shell script).
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use albert_heijn::website::{CurlImpersonateFetcher, FetchRequest, WebsiteFetcher};
use albert_heijn::{Config, Reason};

use super::common::assert_reason;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ah-curl-test-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        Self(dir)
    }

    fn script(&self, body: &str) -> String {
        let path = self.0.join("curl.sh");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();

        path.to_string_lossy().into_owned()
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn request(jar: &Path) -> FetchRequest<'_> {
    FetchRequest {
        url: "https://www.ah.nl/bonus",
        cookie_jar: jar,
    }
}

fn recorder(scratch: &Scratch, output: &str) -> String {
    scratch.script(&format!(
        "echo \"$@\" > '{args}'\ncat > '{stdin}'\nprintf '%s' '{output}'",
        args = scratch.file("args").display(),
        stdin = scratch.file("stdin").display(),
    ))
}

#[tokio::test]
async fn it_passes_the_configuration_on_stdin_and_only_fixed_arguments_in_argv() {
    let scratch = Scratch::new("argv");
    let binary = recorder(&scratch, "<html>x</html>\n200\t\ttext/html\t");
    let config = Config::new()
        .with_curl_binary(binary)
        .with_proxy("http://user:secret@proxy.example:8080");
    let jar = scratch.file("jar");

    let response = CurlImpersonateFetcher::new(&config)
        .fetch(request(&jar))
        .await
        .unwrap();

    assert_eq!(response.status, 200);
    assert_eq!(response.body, "<html>x</html>");
    assert_eq!(response.content_type.as_deref(), Some("text/html"));
    let args = std::fs::read_to_string(scratch.file("args")).unwrap();
    assert_eq!(args.trim(), "-q --impersonate chrome142 --config -");
    assert!(!args.contains("secret") && !args.contains("ah.nl"));
    let stdin = std::fs::read_to_string(scratch.file("stdin")).unwrap();
    assert!(stdin.contains("proxy = \"http://user:secret@proxy.example:8080\""));
    assert!(stdin.contains("url = \"https://www.ah.nl/bonus\""));
    assert!(stdin.contains(&format!("cookie-jar = \"{}\"", jar.display())));
    assert!(stdin.contains("max-time = 20") && stdin.contains("connect-timeout = 5"));
}

#[tokio::test]
async fn it_reports_redirects_and_retry_after() {
    let scratch = Scratch::new("redirect");
    let binary = scratch
        .script("cat > /dev/null\nprintf 'body\\n429\\thttps://www.ah.nl/x\\ttext/html\\t7'");
    let jar = scratch.file("jar");

    let response = CurlImpersonateFetcher::new(&Config::new().with_curl_binary(binary))
        .fetch(request(&jar))
        .await
        .unwrap();

    assert_eq!(response.status, 429);
    assert_eq!(
        response.redirect_url.as_deref(),
        Some("https://www.ah.nl/x")
    );
    assert_eq!(response.retry_after.as_deref(), Some("7"));
}

#[tokio::test]
async fn it_classifies_exit_codes() {
    let scratch = Scratch::new("exit");
    let jar = scratch.file("jar");
    for (code, transient) in [
        (28, true),
        (6, true),
        (7, true),
        (56, true),
        (1, false),
        (60, false),
    ] {
        let binary = scratch.script(&format!("cat > /dev/null\nexit {code}"));

        let error = CurlImpersonateFetcher::new(&Config::new().with_curl_binary(binary))
            .fetch(request(&jar))
            .await
            .unwrap_err();

        assert_eq!(error.is_transient(), transient, "exit {code}");
        let error = error.into_error();
        assert_reason(&error, Reason::Transport);
        assert!(error.message().contains(&format!("exit {code}")));
    }
}

#[tokio::test]
async fn it_fails_without_the_binary_or_with_garbage_output() {
    let scratch = Scratch::new("missing");
    let jar = scratch.file("jar");

    let missing = CurlImpersonateFetcher::new(
        &Config::new().with_curl_binary("/nonexistent/curl-impersonate"),
    )
    .fetch(request(&jar))
    .await
    .unwrap_err();
    assert!(!missing.is_transient());
    assert_reason(&missing.into_error(), Reason::Transport);

    let garbage = scratch.script("cat > /dev/null\nprintf 'no metadata'");
    let error = CurlImpersonateFetcher::new(&Config::new().with_curl_binary(garbage))
        .fetch(request(&jar))
        .await
        .unwrap_err();
    assert_reason(&error.into_error(), Reason::InvalidResponse);
}

#[tokio::test]
async fn it_clears_proxy_environment_variables_for_the_child() {
    let scratch = Scratch::new("env");
    let binary = scratch.script("cat > /dev/null\nprintf 'p=%s\\n200\\t\\ttext/html\\t' \"$HTTPS_PROXY$http_proxy$ALL_PROXY\"");
    let jar = scratch.file("jar");

    let response = CurlImpersonateFetcher::new(&Config::new().with_curl_binary(binary))
        .fetch(request(&jar))
        .await
        .unwrap();

    assert_eq!(response.body, "p=");
}

#[test]
fn it_rejects_control_characters_in_the_curl_configuration() {
    let fetcher = CurlImpersonateFetcher::new(&Config::new().with_proxy("http://p"));
    let jar = Path::new("/tmp/jar");

    for url in [
        "https://www.ah.nl/a\nb",
        "https://www.ah.nl/a\rb",
        "https://www.ah.nl/a\0b",
    ] {
        let error = fetcher
            .curl_config(&FetchRequest {
                url,
                cookie_jar: jar,
            })
            .unwrap_err();

        assert_reason(&error, Reason::InvalidArgument);
    }
    let config = fetcher.curl_config(&request(jar)).unwrap();
    assert!(config.starts_with("silent\nshow-error\ncompressed\n"));
    assert!(config.ends_with('\n'));
}
