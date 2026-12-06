use std::collections::BTreeSet;

impl<R: ExitReason> Applications<R> {
    async fn start_concurrent<M, D>(
        &'static self,
        actor: &Actor<M, R, D>,
        mut pending: Vec<Spec<M, R, D>>,
        mode: ApplicationMode,
        signals: Signals<M, R>,
        prepare: fn(&str) -> io::Result<()>,
        #[cfg(feature = "application-environment-controller")] controller: &'static Controller,
    ) -> io::Result<Result<Vec<&'static str>, StartFailure<R>>>
    where
        M: Clone + Send + 'static,
        D: Default + Send + Sync + 'static,
    {
        // OTP loads the dependency graph before calling concurrent start callbacks.
        let resources: Vec<_> = pending
            .iter_mut()
            .flat_map(|spec| std::mem::take(&mut spec.load_before))
            .copied()
            .collect();
        let load = move || resources.into_iter().try_for_each(prepare);
        #[cfg(feature = "application-environment-controller")]
        controller.wait(load).await??;
        #[cfg(not(feature = "application-environment-controller"))]
        load()?;

        let mut done = BTreeSet::new();
        let mut started = Vec::new();
        let mut in_flight = Vec::new();
        let mut failure = None;
        loop {
            if failure.is_none() {
                let mut next = 0;
                while next < pending.len() {
                    if pending[next]
                        .required_running
                        .iter()
                        .all(|dep| done.contains(dep))
                    {
                        let spec = pending.swap_remove(next);
                        let app = spec.app;
                        let future = self.start_one(
                            actor,
                            spec,
                            mode,
                            signals.clone(),
                            prepare,
                            #[cfg(feature = "application-environment-controller")]
                            controller,
                        );
                        in_flight.push((app, Box::pin(future)));
                    } else {
                        next += 1;
                    }
                }
            }
            if in_flight.is_empty() {
                break;
            }

            let (index, outcome) = poll_fn(|context| {
                for (index, (_, future)) in in_flight.iter_mut().enumerate() {
                    if let Poll::Ready(outcome) = future.as_mut().poll(context) {
                        return Poll::Ready((index, outcome));
                    }
                }
                Poll::Pending
            })
            .await;
            let (app, _) = in_flight.swap_remove(index);
            match outcome {
                Ok(Ok(created)) => {
                    done.insert(app);
                    if created {
                        started.push(app);
                    }
                }
                Ok(Err(error)) => {
                    failure.get_or_insert(Ok(error));
                }
                Err(error) => {
                    failure.get_or_insert(Err(error));
                }
            }
        }

        // A later completion can succeed after the first failure. Roll it back too.
        if let Some(failure) = failure {
            self.rollback_start(
                actor,
                mode,
                started,
                failure,
                #[cfg(feature = "application-environment-controller")]
                controller,
            )
            .await
        } else if pending.is_empty() {
            Ok(Ok(started))
        } else {
            Err(io::Error::other(
                "application dependency graph did not complete",
            ))
        }
    }
}
