use crate::ui::*;
use slint::{
    ComponentHandle, ModelRc,
    platform::{self, WindowEvent, software_renderer::MinimalSoftwareWindow},
};
use std::{cell::Cell, rc::Rc};

struct Headless;
impl platform::Platform for Headless {
    fn create_window_adapter(
        &self,
    ) -> Result<Rc<dyn platform::WindowAdapter>, slint::PlatformError> {
        Ok(MinimalSoftwareWindow::new(Default::default()))
    }
}

#[test]
fn key_repeat_cannot_confirm_removal() -> Result<(), Box<dyn std::error::Error>> {
    platform::set_platform(Box::new(Headless))?;
    for key in ["\n", " "] {
        check_removal(key)?;
    }
    Ok(())
}

fn check_removal(key: &str) -> Result<(), Box<dyn std::error::Error>> {
    let app = AppWindow::new()?;
    let store = app.global::<Store>();
    store.set_package_status(PackageStatus::Ready);
    store.set_view(View::Installed);
    store.set_sections(ModelRc::from([Section {
        apps: ModelRc::from([AppItem {
            id: "media".into(),
            name: "VLC".into(),
            state: AppState::Installed,
            ..Default::default()
        }]),
        ..Default::default()
    }]));
    let requests = Rc::new(Cell::new(0));
    store.on_remove({
        let requests = requests.clone();
        move |id| {
            assert_eq!(id, "media");
            requests.set(requests.get() + 1);
        }
    });
    app.show()?;
    let send = |event| app.window().dispatch_event(event);
    // Tab through the real controls. Only Remove can invoke the callback.
    for _ in 0..12 {
        send(WindowEvent::KeyPressed {
            text: platform::Key::Tab.into(),
        });
        send(WindowEvent::KeyReleased {
            text: platform::Key::Tab.into(),
        });
        send(WindowEvent::KeyPressed { text: key.into() });
        send(WindowEvent::KeyPressRepeated { text: key.into() });
        send(WindowEvent::KeyReleased { text: key.into() });
        assert_eq!(requests.get(), 0, "key repeat confirmed removal");
        send(WindowEvent::KeyPressed { text: key.into() });
        send(WindowEvent::KeyReleased { text: key.into() });
        if requests.get() > 0 {
            break;
        }
    }
    assert_eq!(requests.get(), 1, "two presses should confirm removal");
    app.hide()?;
    Ok(())
}
