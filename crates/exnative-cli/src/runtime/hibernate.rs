use super::{ActorContext, RuntimeError};
use std::cell::RefCell;
use std::future::{Future, pending, poll_fn};
use std::pin::Pin;
use std::task::Poll;

type Task<'a> = Pin<Box<dyn Future<Output = Result<(), RuntimeError>> + Send + 'a>>;
type Resume = Box<dyn for<'a> FnOnce(&'a ActorContext) -> Task<'a> + Send>;

tokio::task_local! {
    static NEXT: RefCell<Option<Resume>>;
}

// Do not represent hibernation as a thrown value or an exit. Neither
// catch nor after in the old stack may intercept this transfer.
pub(super) async fn suspend(resume: Resume) -> Result<(), RuntimeError> {
    NEXT.try_with(|slot| slot.replace(Some(resume)))
        .map_err(|_| RuntimeError::UnsupportedActorOption("hibernate outside an actor entry"))?;
    pending().await
}

enum Step {
    Finished(Result<(), RuntimeError>),
    Hibernate(Resume),
}

pub(super) async fn run<'a>(
    actor: &'a ActorContext,
    entry: impl Future<Output = Result<(), RuntimeError>> + Send + 'a,
) -> Result<(), RuntimeError> {
    let mut task: Task<'a> = Box::pin(entry);
    NEXT.scope(RefCell::new(None), async move {
        loop {
            let step = poll_fn(|cx| match task.as_mut().poll(cx) {
                Poll::Ready(result) => Poll::Ready(Step::Finished(result)),
                Poll::Pending => match NEXT.with(RefCell::take) {
                    Some(resume) => Poll::Ready(Step::Hibernate(resume)),
                    None => Poll::Pending,
                },
            })
            .await;
            match step {
                Step::Finished(result) => return result,
                Step::Hibernate(resume) => {
                    drop(task);
                    actor.wait_for_message().await;
                    // A process that repeatedly hibernates without taking its
                    // message still has to let the scheduler run other actors.
                    tokio::task::yield_now().await;
                    task = resume(actor);
                }
            }
        }
    })
    .await
}
