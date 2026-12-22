//! Check only the module names that reach dispatch and keep their
//! selected source positions for the reachability report.
use super::super::{compiled_module, missing_module, unbounded};
#[cfg(feature = "independent")]
use super::writes;
use super::{Paths, summary::receivers};
use crate::analysis::{EnvKey, Program};
use crate::diagnostic::Diagnostic;
use crate::wire::{Function, Project};
impl Program {
    pub(crate) fn verify_configuration_receivers(
        &mut self,
        project: &Project,
        definitions: &[Function],
    ) -> Result<(), Diagnostic> {
        #[cfg(feature = "independent")]
        self.verify_callback_messages()?;
        #[cfg(feature = "independent")]
        let local = !self.local_dispatch.uses.is_empty();
        #[cfg(not(feature = "independent"))]
        let local = false;
        if !local
            && !self
                .application_env
                .iter()
                .any(|cell| matches!(cell.name, EnvKey::Application(..)))
        {
            return Ok(());
        }
        let paths = Paths::from_cells(&self.application_env);
        #[cfg(feature = "independent")]
        let paths = paths.hydrate(&self.application_env, project.runtime_writes.iter());
        #[cfg(feature = "independent")]
        let paths = writes::include(self, project, paths)?;
        #[cfg(feature = "independent")]
        let mut saved = std::collections::BTreeSet::new();
        'receiver: for (((index, path), _site, _proof_cell, _depth), span) in
            receivers(&self.shapes, &self.functions, &paths)
        {
            let Some(atoms) = paths.atoms(index, path) else {
                continue 'receiver;
            };
            let keys = paths.keys(path);
            #[cfg(feature = "independent")]
            if !self.application_env[_proof_cell]
                .deferred_server_modules
                .is_empty()
            {
                let site = (
                    _site.0.clone(),
                    _site.1.to_owned(),
                    keys[keys.len() - _depth..].to_vec(),
                );
                if let Some(proof) = self.application_env[_proof_cell]
                    .deferred_server_modules
                    .get_mut(&site)
                {
                    proof.verified = true;
                    for atom in atoms {
                        if let Some(error) = proof.invalid_exports.remove(atom) {
                            return Err(error);
                        }
                        if !proof.branches.contains(atom) {
                            if compiled_module(project, atom, definitions.iter()) {
                                return Err(Diagnostic::error("EXN-GENSERVER", proof.failure)
                                    .at(&proof.span));
                            }
                            let location = proof.span.clone();
                            let EnvKey::Application(app, key) = &self.application_env[index].name
                            else {
                                continue 'receiver;
                            };
                            return Err(Diagnostic::error(
                                "EXN-CONFIG-MODULE",
                                missing_module(app, key, keys, atom),
                            )
                            .at(&location));
                        }
                    }
                }
            }
            let cell = &mut self.application_env[index];
            #[cfg(feature = "independent")]
            if !path
                .position
                .is_some_and(|row| paths.pair_key(index, row).is_some())
                && let Some(sites) = paths.origins.get(&(index, keys.to_vec()))
            {
                cell.written_receivers.extend(
                    sites
                        .iter()
                        .filter(|atom| atoms.contains(&atom.name))
                        .cloned(),
                );
            }
            #[cfg(feature = "independent")]
            if paths.replaced.contains(&(index, keys.to_vec()))
                || (path
                    .position
                    .is_some_and(|row| paths.pair_key(index, row).is_some())
                    && paths.replaced.contains(&(index, Vec::new())))
            {
                cell.replaced_defaults.insert(keys.to_vec());
            }
            #[cfg(feature = "independent")]
            if paths.list_len(index).is_some()
                && let Some(row) = path.position
            {
                if paths.saved_row(index, row) {
                    saved.insert((index, keys.to_vec()));
                } else if paths.row_sources.contains_key(&index)
                    && paths.pair_key(index, row).is_some()
                {
                    // A different getter can retain startup rows in the same
                    // list. Only a selected startup field owns its alias.
                    cell.replaced_defaults.insert(keys.to_vec());
                }
                paths.record_row(index, row, cell);
            }
            let EnvKey::Application(app, key) = &cell.name else {
                continue;
            };
            // Standalone files have no Mix configuration; their default
            // :elixir/:time_zone_database setting still tests runtime
            // UndefinedFunctionError on uncompiled providers.
            #[cfg(feature = "independent")]
            if project.standalone && app == "elixir" && key == "time_zone_database" {
                continue;
            }
            if atoms.is_empty() {
                return Err(Diagnostic::error(
                    "EXN-CONFIG-MODULE",
                    unbounded(app, key, keys, paths.unbounded_source(index, path)),
                )
                .at(span));
            }
            #[cfg(feature = "independent")]
            if let Some(row) = path.position
                && paths.is_map_row(index, row)
            {
                cell.map_rows.entry(keys.to_vec()).or_default().insert(row);
            }
            if let Some(key) = keys.last() {
                for row in paths.selected_rows(index, path, key) {
                    cell.keyword_receivers
                        .entry(keys.to_vec())
                        .or_default()
                        .insert(row);
                }
            }
            for atom in atoms {
                if !cell
                    .module_receivers
                    .entry(keys.to_vec())
                    .or_default()
                    .insert(atom.clone())
                {
                    continue;
                }

                if atom == "erlang" || compiled_module(project, atom, definitions.iter()) {
                    continue;
                }
                return Err(Diagnostic::error(
                    "EXN-CONFIG-MODULE",
                    missing_module(app, key, keys, atom),
                )
                .at(span));
            }
        }
        #[cfg(feature = "independent")]
        for (index, keys) in saved {
            // A written pair may share this path with a saved callback.
            self.application_env[index].replaced_defaults.remove(&keys);
        }
        #[cfg(feature = "independent")]
        for cell in &self.application_env {
            if let Some(proof) = cell
                .deferred_server_modules
                .values()
                .find(|proof| !proof.verified)
            {
                return Err(Diagnostic::error("EXN-GENSERVER", proof.failure).at(&proof.span));
            }
        }
        Ok(())
    }
}
