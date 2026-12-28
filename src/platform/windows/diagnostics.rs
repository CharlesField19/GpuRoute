//! Opt-in, read-only local evidence. Never part of automatic production actions.
use super::{discovery::NativeSources, registry::NativePreferenceStore, system::enumerate_gpus};
use crate::{domain::*, scanner::*};
use serde_json::{json, Value};
use std::collections::BTreeMap;
fn row(app: &AppEntry) -> Value {
    json!({"name":app.name,"path":app.target.storage_name(),"publisher":app.publisher,"version":app.version,"source":format!("{:?}",app.source),"size_mb":app.size_mb,"raw":app.preference.raw})
}
struct Recorded {
    native: NativeSources,
    sources: BTreeMap<String, Value>,
}
impl DiscoverySources for Recorded {
    fn discover(
        &mut self,
        source: Source,
        ctx: &mut ScanContext,
    ) -> Result<Vec<AppEntry>, ScanError> {
        let rows = self.native.discover(source, ctx)?;
        self.sources.insert(
            format!("{source:?}"),
            Value::Array(rows.iter().map(row).collect()),
        );
        Ok(rows)
    }
    fn classify(&self, target: &AppTarget) -> PathAccess {
        self.native.classify(target)
    }
}
#[test]
#[ignore = "manual read-only local discovery; writes personal-path evidence only to ignored artifacts"]
fn native_readonly_snapshot() {
    let mut sources = Recorded {
        native: NativeSources::new(Vec::new()),
        sources: BTreeMap::new(),
    };
    // Runtime capability cannot write/delete, even if an accidental service
    // assignment is introduced. No live constructor or configuration API here.
    let store = NativePreferenceStore::read_only();
    let result = scan(
        &mut sources,
        &store,
        ScanContext::new(CancelToken::default()),
    )
    .unwrap();
    let mut gpu_ctx = ScanContext::new(CancelToken::default());
    let gpus = enumerate_gpus(&mut gpu_ctx).unwrap();
    let mut process_ctx = ScanContext::new(CancelToken::default());
    let running = super::system::running_processes(&mut process_ctx).unwrap();
    let apps: Vec<_> = result
        .apps
        .iter()
        .map(|app| {
            let mut value = row(app);
            value["running"] = json!(running.contains(&app.target.identity()));
            value
        })
        .collect();
    let snapshot = json!({"apps":apps,"sources":sources.sources,"warnings":result.warnings.iter().chain(process_ctx.warnings().iter()).map(|w|json!({"source":w.source,"message":w.message})).collect::<Vec<_>>(),"omitted_warnings":result.omitted_warnings,"gpu_warnings":gpu_ctx.warnings().iter().map(|w|json!({"source":w.source,"message":w.message})).collect::<Vec<_>>(),"gpus":gpus.iter().map(|g|json!({"name":g.name,"id":g.adapter_id,"vendor":g.vendor,"role":g.role,"vram_mb":g.vram_mb,"driver":g.driver_version,"pnp":g.pnp_device_id})).collect::<Vec<_>>()});
    std::fs::create_dir_all("artifacts").unwrap();
    std::fs::write(
        "artifacts/task-2-native.json",
        serde_json::to_vec_pretty(&snapshot).unwrap(),
    )
    .unwrap();
    eprintln!("Read-only snapshot: {} apps, {} physical GPUs, {} warnings; personal paths retained only under ignored artifacts",result.apps.len(),gpus.len(),result.warnings.len());
}
