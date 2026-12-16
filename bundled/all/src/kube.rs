//! Bundled `kube` plugin: reads `current-context` (and its namespace, if non-default) directly
//! from `$KUBECONFIG` or `~/.kube/config` without spawning `kubectl`.

use std::fs;
use std::path::PathBuf;

use shellcraft_plugin::{Ctx, Plugin, Segment, Tone};

pub struct Kube;

impl Plugin for Kube {
    fn name(&self) -> &'static str {
        "kube"
    }

    fn describe(&self) -> &'static str {
        "current Kubernetes context and namespace, no kubectl subprocess"
    }

    fn segments(&self, ctx: &Ctx) -> Vec<Segment> {
        let path = kubeconfig_path(ctx);
        let Some(text) = path.and_then(|p| fs::read_to_string(p).ok()) else {
            return Vec::new();
        };
        let Some((context, ns)) = parse_kubeconfig(&text) else {
            return Vec::new();
        };
        let prefix = (ctx.opt)("prefix").unwrap_or_else(|| "k8s:".to_string());
        let label = match ns {
            Some(n) if !n.is_empty() && n != "default" => format!("{prefix}{context}/{n}"),
            _ => format!("{prefix}{context}"),
        };
        vec![Segment::new(label, Tone::Tool)]
    }
}

fn kubeconfig_path(ctx: &Ctx) -> Option<PathBuf> {
    if let Some(kc) = (ctx.env)("KUBECONFIG") {
        let sep = if cfg!(windows) { ';' } else { ':' };
        for part in kc.split(sep).filter(|s| !s.is_empty()) {
            let p = PathBuf::from(part);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    ctx.home.map(|h| h.join(".kube").join("config"))
}

fn unquote(s: &str) -> &str {
    let s = s.trim();
    if let Some(rest) = s.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return &rest[..end];
        }
    }
    if let Some(rest) = s.strip_prefix('\'') {
        if let Some(end) = rest.find('\'') {
            return &rest[..end];
        }
    }
    // Strip unquoted trailing YAML comment (`# ...`).
    let mut prev_ws = false;
    for (idx, ch) in s.char_indices() {
        if ch == '#' && (idx == 0 || prev_ws) {
            return s[..idx].trim_end();
        }
        prev_ws = ch.is_whitespace();
    }
    s
}

/// Extract `(current-context, optional namespace)` from a kubeconfig YAML file.
pub fn parse_kubeconfig(text: &str) -> Option<(String, Option<String>)> {
    let mut current: Option<String> = None;
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("current-context:") {
            let val = unquote(rest);
            if !val.is_empty() {
                current = Some(val.to_string());
                break;
            }
        }
    }
    let ctx_name = current?;

    // Scan the `contexts:` section for a context entry whose `name:` matches `ctx_name`.
    let mut in_contexts = false;
    let mut item_indent: Option<usize> = None;
    let mut in_nested_block: Option<usize> = None;
    let mut entry_name: Option<String> = None;
    let mut entry_ns: Option<String> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
        if indent == 0 && !trimmed.starts_with('-') {
            if in_contexts {
                if entry_name.as_deref() == Some(ctx_name.as_str()) {
                    return Some((ctx_name, entry_ns));
                }
                in_contexts = false;
                item_indent = None;
                in_nested_block = None;
            }
            if trimmed.starts_with("contexts:") {
                in_contexts = true;
            }
            continue;
        }
        if !in_contexts {
            continue;
        }
        if let Some(nest) = in_nested_block {
            if indent > nest {
                continue;
            }
            in_nested_block = None;
        }
        if let Some(rest) = trimmed.strip_prefix("- ") {
            let is_top_item = item_indent.map_or(true, |i| indent <= i);
            if is_top_item {
                item_indent = Some(indent);
                if entry_name.as_deref() == Some(ctx_name.as_str()) {
                    return Some((ctx_name, entry_ns));
                }
                entry_name = None;
                entry_ns = None;
                if let Some(n) = rest.trim().strip_prefix("name:") {
                    entry_name = Some(unquote(n).to_string());
                } else if let Some(n) = rest.trim().strip_prefix("namespace:") {
                    entry_ns = Some(unquote(n).to_string());
                }
            }
        } else if trimmed.starts_with("extensions:") {
            in_nested_block = Some(indent);
        } else if let Some(n) = trimmed.strip_prefix("name:") {
            entry_name = Some(unquote(n).to_string());
        } else if let Some(n) = trimmed.strip_prefix("namespace:") {
            entry_ns = Some(unquote(n).to_string());
        }
    }
    if entry_name.as_deref() == Some(ctx_name.as_str()) {
        return Some((ctx_name, entry_ns));
    }
    Some((ctx_name, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_context_and_namespace() {
        let yaml = r#"
apiVersion: v1
kind: Config
current-context: prod-eu
contexts:
- context:
    cluster: dev
    namespace: staging
  name: dev-ctx
- context:
    cluster: prod
    namespace: payments
  name: prod-eu
users: []
"#;
        assert_eq!(
            parse_kubeconfig(yaml),
            Some(("prod-eu".into(), Some("payments".into())))
        );
    }

    #[test]
    fn parses_quoted_context_without_namespace() {
        let yaml = "current-context: \"minikube\" # local\n";
        assert_eq!(parse_kubeconfig(yaml), Some(("minikube".into(), None)));
    }

    #[test]
    fn strips_inline_yaml_comments() {
        let yaml = "current-context: prod-eu # primary\ncontexts:\n- name: prod-eu # ctx\n  context:\n    namespace: payments # team\n";
        assert_eq!(
            parse_kubeconfig(yaml),
            Some(("prod-eu".into(), Some("payments".into())))
        );
    }
}
