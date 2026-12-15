//! Zero-subprocess cloud & environment prompt segments: `terraform`, `container`, and `aws`.

use std::fs;
use std::path::Path;

use shellcraft_plugin::{Ctx, Plugin, Segment, Tone};

/// Active Terraform workspace from `.terraform/environment` or `$TF_WORKSPACE`.
pub struct Terraform;

impl Plugin for Terraform {
    fn name(&self) -> &'static str {
        "terraform"
    }

    fn describe(&self) -> &'static str {
        "active Terraform workspace from .terraform/environment, no terraform subprocess"
    }

    fn segments(&self, ctx: &Ctx) -> Vec<Segment> {
        let Some(ws) = terraform_workspace(ctx.cwd, ctx.env) else {
            return Vec::new();
        };
        let prefix = (ctx.opt)("prefix").unwrap_or_else(|| "tf:".to_string());
        vec![Segment::new(format!("{prefix}{ws}"), Tone::Tool)]
    }
}

fn has_tf_files(dir: &Path) -> bool {
    let Ok(rd) = fs::read_dir(dir) else {
        return false;
    };
    rd.flatten().any(|e| {
        e.file_name()
            .to_str()
            .is_some_and(|n| n.ends_with(".tf") || n.ends_with(".tf.json"))
    })
}

pub fn terraform_workspace(cwd: &Path, env: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let dot_tf = cwd.join(".terraform");
    let env_file = dot_tf.join("environment");
    if let Ok(raw) = fs::read_to_string(&env_file) {
        let ws = raw.trim();
        if !ws.is_empty() {
            return Some(ws.to_string());
        }
    }
    if dot_tf.is_dir() || has_tf_files(cwd) {
        if let Some(ws) = env("TF_WORKSPACE").filter(|s| !s.trim().is_empty()) {
            return Some(ws.trim().to_string());
        }
        if dot_tf.is_dir() {
            return Some("default".to_string());
        }
    }
    None
}

/// Container badge when running inside Docker, Podman, or a devcontainer.
pub struct Container;

impl Plugin for Container {
    fn name(&self) -> &'static str {
        "container"
    }

    fn describe(&self) -> &'static str {
        "container badge when inside Docker, Podman, or a devcontainer"
    }

    fn segments(&self, ctx: &Ctx) -> Vec<Segment> {
        let Some(kind) = detect_container(ctx.env) else {
            return Vec::new();
        };
        let prefix = (ctx.opt)("prefix").unwrap_or_else(|| "ctr:".to_string());
        vec![Segment::new(format!("{prefix}{kind}"), Tone::Dim)]
    }
}

pub fn detect_container(env: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    if let Some(c) = env("container").filter(|s| !s.trim().is_empty()) {
        return Some(c.trim().to_string());
    }
    if env("REMOTE_CONTAINERS").is_some() || env("CODESPACES").is_some() {
        return Some("devcontainer".to_string());
    }
    if Path::new("/.dockerenv").exists() {
        return Some("docker".to_string());
    }
    if Path::new("/run/.containerenv").exists() {
        return Some("podman".to_string());
    }
    None
}

/// Active AWS profile (and optional region) from environment variables.
pub struct Aws;

impl Plugin for Aws {
    fn name(&self) -> &'static str {
        "aws"
    }

    fn describe(&self) -> &'static str {
        "active AWS profile and region from environment variables"
    }

    fn segments(&self, ctx: &Ctx) -> Vec<Segment> {
        let Some(profile) = (ctx.env)("AWS_PROFILE")
            .or_else(|| (ctx.env)("AWS_DEFAULT_PROFILE"))
            .filter(|s| !s.trim().is_empty())
        else {
            return Vec::new();
        };
        let region = (ctx.env)("AWS_REGION")
            .or_else(|| (ctx.env)("AWS_DEFAULT_REGION"))
            .filter(|s| !s.trim().is_empty());
        let prefix = (ctx.opt)("prefix").unwrap_or_else(|| "aws:".to_string());
        let label = match region {
            Some(r) => format!("{prefix}{}@{}", profile.trim(), r.trim()),
            None => format!("{prefix}{}", profile.trim()),
        };
        vec![Segment::new(label, Tone::Warn)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terraform_reads_environment_file() {
        let dir = std::env::temp_dir().join(format!("sc-tf-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".terraform")).unwrap();
        fs::write(dir.join(".terraform/environment"), "staging\n").unwrap();
        assert_eq!(
            terraform_workspace(&dir, &|_| None).as_deref(),
            Some("staging")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn container_detects_env() {
        assert_eq!(
            detect_container(&|k| (k == "container").then(|| "podman".into())).as_deref(),
            Some("podman")
        );
        assert_eq!(
            detect_container(&|k| (k == "REMOTE_CONTAINERS").then(|| "true".into())).as_deref(),
            Some("devcontainer")
        );
    }

    #[test]
    fn aws_formats_profile_and_region() {
        let env = |k: &str| match k {
            "AWS_PROFILE" => Some("prod".into()),
            "AWS_REGION" => Some("us-east-1".into()),
            _ => None,
        };
        let none = |_: &str| None;
        let ctx = Ctx {
            cwd: Path::new("."),
            home: None,
            cache_dir: None,
            env: &env,
            opt: &none,
        };
        assert_eq!(
            Aws.segments(&ctx),
            vec![Segment::new("aws:prod@us-east-1", Tone::Warn)]
        );
    }
}
