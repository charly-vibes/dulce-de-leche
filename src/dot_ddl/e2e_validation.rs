//! `[e2e]` config validation warnings (design D5) — split out of
//! `config.rs` to keep the app-role file inside pretender's line budget.
//!
//! Called from `DdlConfig::validate`; same crate, so a second
//! `impl DdlConfig` block extends the type without re-export churn.

use super::{DdlConfig, DeclaredProbe, ServiceEnvRunner};
use genesis::config::ConfigValidation;

impl DdlConfig {
    /// Validation warnings for the `[e2e]` section (design D5): unknown or
    /// duplicate probe ids, `service-env` with neither/both of `unit` and
    /// `image`, runner/unit mismatches, `probe_ids` naming undeclared or
    /// unknown probes, and `budget_secs` of 0.
    pub(super) fn validate_e2e(&self, results: &mut Vec<ConfigValidation>) {
        self.warn_probe_identities(results);
        for probe in &self.e2e.probes {
            self.warn_probe_params(probe, results);
        }
    }

    /// Warn on unknown and duplicate `[[e2e.probes]]` ids.
    fn warn_probe_identities(&self, results: &mut Vec<ConfigValidation>) {
        let mut seen: Vec<&str> = Vec::new();
        for probe in &self.e2e.probes {
            let id = probe.id();
            if !matches!(id, "scale" | "service-env") {
                results.push(ConfigValidation::warning(
                    "e2e.probes",
                    format!("unknown probe id '{id}', expected one of: scale, service-env"),
                ));
            }
            if seen.contains(&id) {
                results.push(ConfigValidation::warning(
                    "e2e.probes",
                    format!("duplicate probe id '{id}'"),
                ));
            }
            seen.push(id);
        }
    }

    /// Per-entry warnings, dispatched on the declared probe's variant.
    fn warn_probe_params(&self, probe: &DeclaredProbe, results: &mut Vec<ConfigValidation>) {
        match probe {
            DeclaredProbe::Scale { budget_secs, .. } if *budget_secs == 0 => {
                results.push(ConfigValidation::warning(
                    "e2e.probes.scale.budget_secs",
                    "budget_secs must be greater than 0",
                ));
            }
            DeclaredProbe::Scale { .. } => {}
            DeclaredProbe::ServiceEnv {
                runner,
                unit,
                image,
                probe_ids,
                ..
            } => {
                Self::warn_service_env_runner(*runner, unit.as_deref(), image.as_deref(), results);
                self.warn_service_env_probe_ids(probe_ids, results);
            }
        }
    }

    /// Warn when a `service-env` runner is missing its required parameter.
    fn warn_service_env_runner(
        runner: ServiceEnvRunner,
        unit: Option<&str>,
        image: Option<&str>,
        results: &mut Vec<ConfigValidation>,
    ) {
        if unit.is_some() && image.is_some() {
            results.push(ConfigValidation::warning(
                "e2e.probes.service-env",
                "service-env entry must set exactly one of `unit` or `image`, not both",
            ));
            return;
        }
        let required = match runner {
            ServiceEnvRunner::Systemd if unit.is_none() => Some("`unit`"),
            ServiceEnvRunner::Container if image.is_none() => Some("`image`"),
            _ => None,
        };
        if let Some(field) = required {
            let runner = format!("{runner:?}").to_lowercase();
            results.push(ConfigValidation::warning(
                "e2e.probes.service-env",
                format!("runner = \"{runner}\" requires {field}"),
            ));
        }
    }

    /// Warn on `probe_ids` naming an unknown or undeclared probe.
    fn warn_service_env_probe_ids(
        &self,
        probe_ids: &[String],
        results: &mut Vec<ConfigValidation>,
    ) {
        for probe_id in probe_ids {
            let known = matches!(probe_id.as_str(), "scale" | "service-env");
            if !known {
                results.push(ConfigValidation::warning(
                    "e2e.probes.service-env.probe_ids",
                    format!("probe_ids names unknown probe '{probe_id}'"),
                ));
            } else if !self.e2e.probes.iter().any(|p| p.id() == probe_id) {
                results.push(ConfigValidation::warning(
                    "e2e.probes.service-env.probe_ids",
                    format!("probe_ids names undeclared probe '{probe_id}'"),
                ));
            }
        }
    }
}
