//! Process-service calls are diagnosed at their public entry point, even
//! when their source definitions would lead to a lower-level actor call.
//! Reading a behaviour's callback list requires no running process.
use super::FunctionId;

pub(super) fn is_process_service(id: &FunctionId) -> bool {
    if id.name == "behaviour_info" && id.arity == 1 {
        return false;
    }
    match id.module.as_str() {
        // Building an init result reads options without starting a process.
        "DynamicSupervisor" if id.name == "init" && id.arity == 1 => false,
        "GenServer"
        | "Agent"
        | "Task"
        | "Task.Supervisor"
        | "DynamicSupervisor"
        | "Registry"
        | "gen_server"
        | "gen"
        | "gen_statem"
        | "gen_event"
        | "proc_lib"
        | "supervisor"
        | "application_controller"
        | "application_master"
        | "global"
        | "pg"
        | "erpc"
        | "rpc" => true,
        // Starting and stopping applications runs their supervision trees;
        // reading their environment does not.
        "Application" | "application" => matches!(
            id.name.as_str(),
            "start" | "ensure_started" | "ensure_all_started" | "stop" | "started_applications"
        ),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reflection_does_not_call_the_service() {
        assert!(!is_process_service(&FunctionId::new(
            "DynamicSupervisor",
            "init",
            1
        )));
        assert!(is_process_service(&FunctionId::new(
            "DynamicSupervisor",
            "start_link",
            1
        )));
        for module in ["GenServer", "gen_server", "supervisor"] {
            assert!(!is_process_service(&FunctionId::new(
                module,
                "behaviour_info",
                1
            )));
            assert!(is_process_service(&FunctionId::new(
                module,
                "behaviour_info",
                2
            )));
        }
        for module in ["GenServer", "gen_server"] {
            assert!(is_process_service(&FunctionId::new(module, "call", 3)));
        }
    }
}
