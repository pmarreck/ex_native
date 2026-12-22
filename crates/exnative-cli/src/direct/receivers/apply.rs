use super::{BTreeSet, Flow, Function, Parameter, References};
impl Flow {
    pub(in crate::direct) fn apply(mut self, functions: &mut [Function], refs: &mut [References]) {
        let propagate = |mut pending: BTreeSet<Parameter>| {
            let mut reached = BTreeSet::new();
            while let Some(p) = pending.pop_first() {
                if let Some(callers) = self.forwarded.get(&p) {
                    pending.extend(callers.difference(&reached).cloned());
                }
                reached.insert(p);
            }
            reached
        };
        let mut registrations = self.registrations.inputs;
        let returned = self
            .returns
            .apply(&mut registrations, &self.forwarded, refs);
        self.receivers.extend(returned.callers);
        self.specialized.extend(returned.selectors);
        self.directory_roles.apply(&registrations, refs);
        for (callee, directory) in self.registrations.parameters {
            if registrations.contains(&callee) {
                self.receivers.insert(directory);
            }
        }
        for (callee, file, alias, value) in self.registrations.sites {
            if registrations.contains(&callee) {
                self.dispatch_sites.push((file, alias, value));
            }
        }
        let receivers = propagate(self.receivers);
        // Module receivers may be bare Erlang atoms. Link the provider
        // even when the source contains no Elixir alias to report.
        for receiver in receivers.iter().chain(&registrations) {
            if let Some(owners) = self.owners.get(receiver) {
                for (file, owner) in owners {
                    refs[*file].linked_modules.insert(owner.clone());
                }
            }
            if let Some(providers) = self.providers.get(receiver) {
                for &(file, provider) in providers {
                    refs[file].helpers.insert(provider);
                }
            }
        }
        let specialized = propagate(self.specialized);
        let apply_args = propagate(self.apply_args);
        // Only projects that actually read environment snapshots need
        // to specialize a forwarded Keyword.get key for this analysis.
        if !self.reads.iter().any(|p| p.name == "get_all_env") {
            self.reads.retain(|p| p.module != "Elixir.Keyword");
        }
        let reads = propagate(self.reads);
        let writes = propagate(self.writes);
        for f in functions {
            if f.lifted {
                continue;
            }
            let Some(module) = &f.module_atom else {
                continue;
            };
            for index in 0..f.arity {
                let key = Parameter {
                    module: module.clone(),
                    name: f.name.clone(),
                    arity: f.arity,
                    index,
                };
                if registrations.contains(&key) || returned.addresses.contains(&key) {
                    f.registration_params.push(index);
                }
                if apply_args.contains(&key) {
                    f.apply_args.push(index);
                }
                if writes.contains(&key) {
                    f.write_params.push(index);
                }
                if reads.contains(&key) {
                    f.read_params.push(index);
                }
                // A helper can return the same tuple to a request and a data
                // consumer. Retain the module parameter inside the helper.
                // Only the callers reached by the return graph contribute
                // receiver sites below.
                if receivers.contains(&key) || returned.modules.contains(&key) {
                    f.module_params.push(index);
                } else if specialized.contains(&key) {
                    f.literal_params.push(index);
                }
            }
        }
        for (file, site, alias) in self.start_tuples {
            refs[file].start_tuples.insert(alias, site);
        }
        for (file, (line, column), value) in self.dispatch_sites {
            refs[file].receivers.insert((line, column, value));
        }
        for (callee, file, (line, column), value) in self.arguments {
            if receivers.contains(&callee) {
                refs[file].receivers.insert((line, column, value));
            }
        }
    }
}
