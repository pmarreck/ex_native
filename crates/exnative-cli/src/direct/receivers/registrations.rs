//! A via tuple passed as data is not evidence of a module reference.
//! Remember the directory site until the forwarding graph is complete.
use super::{Argument, BTreeSet, Flow, Parameter, Position, Term, atom, position};

#[derive(Default)]
pub(super) struct Registrations {
    pub inputs: BTreeSet<Parameter>,
    pub parameters: Vec<(Parameter, Parameter)>,
    pub sites: Vec<(Parameter, usize, Position, String)>,
}

impl Flow {
    pub(super) fn record_directory(
        &mut self,
        callee: &Parameter,
        address: &Term,
        param: &impl Fn(&Term) -> Option<Parameter>,
    ) {
        let Some((meta, fields)) = super::super::remote::via_fields(std::slice::from_ref(address))
        else {
            return;
        };
        self.providers
            .entry(callee.clone())
            .or_default()
            .insert((self.file, super::super::helpers::Helper::ServerReport));
        if let Some(slot) = param(&fields[1]) {
            self.registrations.parameters.push((callee.clone(), slot));
            return;
        }
        let Some(value) = atom(&fields[1]) else {
            return;
        };
        if let Some(provider) = super::super::helpers::provider(value) {
            self.providers
                .entry(callee.clone())
                .or_default()
                .insert((self.file, provider));
        }
        if let Some(site) = position(meta)
            && let Some(&alias) = self.source.literal(&Argument {
                site,
                name: "{}".into(),
                arity: 3,
                index: 1,
            })
        {
            self.registrations
                .sites
                .push((callee.clone(), self.file, alias, value.to_owned()));
        }
    }
}
