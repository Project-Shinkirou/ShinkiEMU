use super::*;
use shinki_emu_manager_ui_slint::tr;

pub(super) fn finish_activation<C: ManagerController>(
    controller: &std::rc::Rc<std::cell::RefCell<C>>,
    adapter: &std::rc::Weak<SlintManagerAdapter>,
    event: FilterEvent,
) {
    let (accepted, error) = match event {
        FilterEvent::Activated => (Some(true), None),
        FilterEvent::Rejected(error) => (Some(false), Some(error)),
        FilterEvent::RenderFailed(error) => (None, Some(error)),
    };
    let rollback_error = accepted.and_then(|accepted| {
        match controller.borrow_mut().finish_filter_activation(accepted) {
            Ok(model) => {
                if let Some(model) = model {
                    apply_model(adapter, &model);
                }
                None
            }
            Err(error) => Some(error),
        }
    });
    if let Some(adapter) = adapter.upgrade() {
        if let Some(error) = error {
            let error = match rollback_error {
                Some(rollback) => format!("{error}; {rollback}"),
                None => error,
            };
            report_error(adapter.window(), &error);
        }
        if accepted == Some(false) {
            // The rejected encoder was discarded; give the previous chain a
            // chance to present even if the core publishes no further frame.
            adapter.window().window().request_redraw();
        }
    }
}

type FilterChange<'a, C> = dyn Fn(&mut C, FilterApply<'_>) -> Result<ManagerViewModel, String> + 'a;

/// Run a filter change through the renderer; a failed parameter shows under its field.
fn wire<C: ManagerController, R: ShinkiUnderlayRenderer>(
    wiring: &Wiring<C>,
    renderer: &std::rc::Rc<std::cell::RefCell<R>>,
) -> impl Fn(Option<&str>, &FilterChange<'_, C>) + Clone + use<C, R> {
    let wiring = wiring.clone();
    let renderer = renderer.clone();
    move |field, change| {
        let action = |c: &mut C| {
            change(c, &mut |settings| {
                renderer.borrow_mut().configure_filter(settings)
            })
        };
        match field {
            Some(key) => wiring.run_field(FieldScope::Filter, key, action),
            None => wiring.run(action),
        }
        if let Some(window) = wiring.window.upgrade() {
            window.window().request_redraw();
        }
    }
}

pub(super) fn install<C: ManagerController, R: ShinkiUnderlayRenderer>(
    wiring: &Wiring<C>,
    renderer: &std::rc::Rc<std::cell::RefCell<R>>,
) {
    let Some(window) = wiring.window.upgrade() else {
        return;
    };
    {
        use shinki_emu_manager_domain::commands::{FiltersAction, bind_filters};
        let run = wire(wiring, renderer);
        bind_filters(&window, move |action| match action {
            FiltersAction::SetPreset(preset) => {
                run(None, &|c, apply| {
                    c.set_filter_preset(preset.as_str(), apply)
                });
            }
            FiltersAction::Restore => {
                run(None, &|c, apply| {
                    c.edit_filter_chain(FilterChainEdit::Restore, apply)
                });
            }
            FiltersAction::SelectStage(index) => {
                run(None, &|c, apply| {
                    c.edit_filter_chain(FilterChainEdit::Select(index), apply)
                });
            }
            FiltersAction::AddStage(id) => {
                run(None, &|c, apply| {
                    c.edit_filter_chain(FilterChainEdit::Add(id.as_str()), apply)
                });
            }
            FiltersAction::RemoveStage(index) => {
                run(None, &|c, apply| {
                    c.edit_filter_chain(FilterChainEdit::Remove(index), apply)
                });
            }
            FiltersAction::MoveStage(from, to) => {
                run(None, &|c, apply| {
                    c.edit_filter_chain(FilterChainEdit::Move { from, to }, apply)
                });
            }
            FiltersAction::FieldChanged(key, value) => {
                run(Some(key.as_str()), &|c, apply| {
                    c.set_filter_parameter(key.as_str(), value.as_str(), apply)
                });
            }
            FiltersAction::ResetParameters => {
                run(None, &|c, apply| c.reset_filter_parameters(apply))
            }
        });
    }
    let filters = window.global::<Filters>();
    let run = wire(wiring, renderer);
    filters.on_load_source(move || {
        let run = run.clone();
        platform::pick_file(
            tr!("选择外部画面效果（HLSL）"),
            &[platform::FileFilter {
                label: "HLSL",
                extensions: &["hlsl"],
            }],
            Box::new(move |picked| {
                run(None, &|c, apply| {
                    c.load_filter_source(picked.as_deref().map_err(Clone::clone)?, apply)
                });
            }),
        );
    });
}
