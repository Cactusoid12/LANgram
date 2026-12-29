pub mod app;
pub mod emoji;
pub mod i18n;
pub mod media;
pub mod net;

#[cfg(target_os = "android")]
mod android_helpers {
    use crate::app::{NativeImeBridge, NativeImeColors, NativeImePoll, NativeImeTarget};
    use android_activity::AndroidApp;
    use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
    use jni::{JNIEnv, JavaVM};

    const SOFT_INPUT_ADJUST_RESIZE: i32 = 0x10;

    pub struct MulticastLockGuard {
        vm: *mut jni::sys::JavaVM,
        lock: GlobalRef,
    }

    impl Drop for MulticastLockGuard {
        fn drop(&mut self) {
            if let Ok(vm) = unsafe { JavaVM::from_raw(self.vm) } {
                if let Ok(mut env) = vm.attach_current_thread() {
                    let _ = env.call_method(self.lock.as_obj(), "release", "()V", &[]);
                    let _ = env.exception_clear();
                }
            }
        }
    }

    fn with_env_and_activity<F, R>(app: &AndroidApp, f: F) -> Option<R>
    where
        F: FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> Option<R>,
    {
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }.ok()?;
        let mut env = vm.attach_current_thread().ok()?;
        let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
        let res = f(&mut env, &activity);
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        // IMPORTANT: do not delete the borrowed global activity reference!
        std::mem::forget(activity);
        res
    }

    pub fn acquire_multicast_lock(app: &AndroidApp) -> Option<MulticastLockGuard> {
        let vm_ptr: *mut jni::sys::JavaVM = app.vm_as_ptr().cast();
        let lock = with_env_and_activity(app, |env, activity| {
            let app_ctx = env
                .call_method(
                    activity,
                    "getApplicationContext",
                    "()Landroid/content/Context;",
                    &[],
                )
                .ok()?
                .l()
                .ok()?;
            let service_name = env.new_string("wifi").ok()?;
            let wifi_mgr = env
                .call_method(
                    &app_ctx,
                    "getSystemService",
                    "(Ljava/lang/String;)Ljava/lang/Object;",
                    &[JValue::Object(&service_name)],
                )
                .ok()?
                .l()
                .ok()?;
            if wifi_mgr.is_null() {
                return None;
            }
            let tag = env.new_string("langram").ok()?;
            let lock_obj = env
                .call_method(
                    &wifi_mgr,
                    "createMulticastLock",
                    "(Ljava/lang/String;)Landroid/net/wifi/WifiManager$MulticastLock;",
                    &[JValue::Object(&tag)],
                )
                .ok()?
                .l()
                .ok()?;
            if lock_obj.is_null() {
                return None;
            }
            let _ = env.call_method(
                &lock_obj,
                "setReferenceCounted",
                "(Z)V",
                &[JValue::Bool(0)],
            );
            let _ = env.call_method(&lock_obj, "acquire", "()V", &[]);
            env.new_global_ref(&lock_obj).ok()
        })?;
        Some(MulticastLockGuard { vm: vm_ptr, lock })
    }

    pub fn set_soft_input_adjust_resize(app: &AndroidApp) {
        let _ = with_env_and_activity(app, |env, activity| {
            let window = env
                .call_method(activity, "getWindow", "()Landroid/view/Window;", &[])
                .ok()?
                .l()
                .ok()?;
            if !window.is_null() {
                let _ = env.call_method(
                    &window,
                    "setSoftInputMode",
                    "(I)V",
                    &[JValue::Int(SOFT_INPUT_ADJUST_RESIZE)],
                );
            }
            Some(())
        });
    }

    fn load_app_class(app: &AndroidApp, class_name: &str) -> Option<GlobalRef> {
        with_env_and_activity(app, |env, activity| {
            let loader = env
                .call_method(
                    activity,
                    "getClassLoader",
                    "()Ljava/lang/ClassLoader;",
                    &[],
                )
                .ok()?
                .l()
                .ok()?;
            if loader.is_null() {
                return None;
            }
            let j_name = env.new_string(class_name).ok()?;
            let cls_obj = env
                .call_method(
                    &loader,
                    "loadClass",
                    "(Ljava/lang/String;)Ljava/lang/Class;",
                    &[JValue::Object(&j_name)],
                )
                .ok()?
                .l()
                .ok()?;
            if cls_obj.is_null() {
                return None;
            }
            env.new_global_ref(&cls_obj).ok()
        })
    }

    pub fn start_bg_service(app: &AndroidApp) {
        if let Some(cls_ref) = load_app_class(app, "com.langram.app.LangramBgService") {
            let _ = with_env_and_activity(app, |env, activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let _ = env.call_static_method(
                    cls,
                    "start",
                    "(Landroid/app/Activity;)V",
                    &[JValue::Object(activity)],
                );
                Some(())
            });
        }
    }

    pub fn stop_bg_service(app: &AndroidApp) {
        if let Some(cls_ref) = load_app_class(app, "com.langram.app.LangramBgService") {
            let _ = with_env_and_activity(app, |env, activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let _ = env.call_static_method(
                    cls,
                    "stop",
                    "(Landroid/app/Activity;)V",
                    &[JValue::Object(activity)],
                );
                Some(())
            });
        }
    }

    pub fn hide_ime(app: &AndroidApp) {
        if let Some(cls_ref) = load_app_class(app, "com.langram.app.LangramIme") {
            let _ = with_env_and_activity(app, |env, activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let _ = env.call_static_method(
                    cls,
                    "hide",
                    "(Landroid/app/Activity;)V",
                    &[JValue::Object(activity)],
                );
                Some(())
            });
        }
    }

    pub fn detect_android_locale(app: &AndroidApp) -> Option<String> {
        let cls_ref = load_app_class(app, "com.langram.app.LangramIme")?;
        with_env_and_activity(app, |env, activity| {
            let cls: &JClass<'_> = cls_ref.as_obj().into();
            let obj = env
                .call_static_method(
                    cls,
                    "getSystemLocale",
                    "(Landroid/app/Activity;)Ljava/lang/String;",
                    &[JValue::Object(activity)],
                )
                .ok()?
                .l()
                .ok()?;
            if obj.is_null() {
                return None;
            }
            let jstr = JString::from(obj);
            env.get_string(&jstr).ok().map(Into::into)
        })
    }

    pub struct AndroidNotifier {
        app: AndroidApp,
        notify_class: Option<GlobalRef>,
    }

    impl AndroidNotifier {
        pub fn new(app: AndroidApp) -> Self {
            let notify_class = load_app_class(&app, "com.langram.app.LangramNotify");
            if let Some(cls_ref) = &notify_class {
                let _ = with_env_and_activity(&app, |env, activity| {
                    let cls: &JClass<'_> = cls_ref.as_obj().into();
                    let _ = env.call_static_method(
                        cls,
                        "ensurePermission",
                        "(Landroid/app/Activity;)V",
                        &[JValue::Object(activity)],
                    );
                    Some(())
                });
            }
            Self { app, notify_class }
        }

        pub fn show(&self, title: &str, body: &str) {
            let Some(cls_ref) = &self.notify_class else {
                return;
            };
            let _ = with_env_and_activity(&self.app, |env, activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let j_title = env.new_string(title).ok()?;
                let j_body = env.new_string(body).ok()?;
                let _ = env.call_static_method(
                    cls,
                    "show",
                    "(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;)V",
                    &[
                        JValue::Object(activity),
                        JValue::Object(&j_title),
                        JValue::Object(&j_body),
                    ],
                );
                Some(())
            });
        }
    }

    pub struct AndroidNativeIme {
        app: AndroidApp,
        ime_class: Option<GlobalRef>,
        picker_class: Option<GlobalRef>,
        gallery_class: Option<GlobalRef>,
        updater_class: Option<GlobalRef>,
    }

    impl AndroidNativeIme {
        pub fn new(app: AndroidApp) -> Self {
            let ime_class = load_app_class(&app, "com.langram.app.LangramIme");
            let picker_class = load_app_class(&app, "com.langram.app.LangramPickerActivity");
            let gallery_class = load_app_class(&app, "com.langram.app.LangramGallery");
            let updater_class = load_app_class(&app, "com.langram.app.LangramUpdater");
            Self {
                app,
                ime_class,
                picker_class,
                gallery_class,
                updater_class,
            }
        }
    }

    impl NativeImeBridge for AndroidNativeIme {
        fn show(
            &self,
            initial_text: &str,
            hint: &str,
            submit_label: &str,
            target: NativeImeTarget,
            colors: NativeImeColors,
        ) {
            let Some(cls_ref) = &self.ime_class else {
                self.app.show_soft_input(false);
                return;
            };
            let _ = with_env_and_activity(&self.app, |env, activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let j_text = env.new_string(initial_text).ok()?;
                let j_hint = env.new_string(hint).ok()?;
                let j_submit = env.new_string(submit_label).ok()?;
                let _ = env.call_static_method(
                    cls,
                    "show",
                    "(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;IIIIII)V",
                    &[
                        JValue::Object(activity),
                        JValue::Object(&j_text),
                        JValue::Object(&j_hint),
                        JValue::Object(&j_submit),
                        JValue::Int(target as i32),
                        JValue::Int(colors.bg as i32),
                        JValue::Int(colors.input_bg as i32),
                        JValue::Int(colors.text as i32),
                        JValue::Int(colors.hint as i32),
                        JValue::Int(colors.accent as i32),
                    ],
                );
                Some(())
            });
        }

        fn hide(&self) {
            let Some(cls_ref) = &self.ime_class else {
                self.app.hide_soft_input(false);
                return;
            };
            let _ = with_env_and_activity(&self.app, |env, activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let _ = env.call_static_method(
                    cls,
                    "hide",
                    "(Landroid/app/Activity;)V",
                    &[JValue::Object(activity)],
                );
                Some(())
            });
        }

        fn move_to_background(&self) {
            let _ = with_env_and_activity(&self.app, |env, activity| {
                let _ = env.call_method(
                    activity,
                    "moveTaskToBack",
                    "(Z)Z",
                    &[JValue::Bool(1)],
                );
                Some(())
            });
        }

        fn pick_avatar(&self) {
            let Some(cls_ref) = &self.picker_class else {
                return;
            };
            let _ = with_env_and_activity(&self.app, |env, activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let _ = env.call_static_method(
                    cls,
                    "launch",
                    "(Landroid/app/Activity;)V",
                    &[JValue::Object(activity)],
                );
                Some(())
            });
        }

        fn poll_picked_avatar(&self) -> Option<std::path::PathBuf> {
            let cls_ref = self.picker_class.as_ref()?;
            with_env_and_activity(&self.app, |env, _activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let obj = env
                    .call_static_method(cls, "pollPickedPath", "()Ljava/lang/String;", &[])
                    .ok()?
                    .l()
                    .ok()?;
                if obj.is_null() {
                    return None;
                }
                let jstr = JString::from(obj);
                let s: String = env.get_string(&jstr).ok()?.into();
                if s.is_empty() {
                    None
                } else {
                    Some(std::path::PathBuf::from(s))
                }
            })
        }

        fn pick_media(&self) {
            let Some(cls_ref) = &self.picker_class else {
                return;
            };
            let _ = with_env_and_activity(&self.app, |env, activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let _ = env.call_static_method(
                    cls,
                    "launchMedia",
                    "(Landroid/app/Activity;)V",
                    &[JValue::Object(activity)],
                );
                Some(())
            });
        }

        fn pick_file(&self) {
            let Some(cls_ref) = &self.picker_class else {
                return;
            };
            let _ = with_env_and_activity(&self.app, |env, activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let _ = env.call_static_method(
                    cls,
                    "launchFile",
                    "(Landroid/app/Activity;)V",
                    &[JValue::Object(activity)],
                );
                Some(())
            });
        }

        fn poll_picked_media(&self) -> Option<String> {
            // Check gallery multi-select queue first, then single picker result
            if let Some(gcls) = &self.gallery_class {
                let res = with_env_and_activity(&self.app, |env, _activity| {
                    let cls: &JClass<'_> = gcls.as_obj().into();
                    let obj = env
                        .call_static_method(cls, "pollPreparedMedia", "()Ljava/lang/String;", &[])
                        .ok()?
                        .l()
                        .ok()?;
                    if obj.is_null() {
                        return None;
                    }
                    let jstr = JString::from(obj);
                    let s: String = env.get_string(&jstr).ok()?.into();
                    if s.is_empty() { None } else { Some(s) }
                });
                if res.is_some() {
                    return res;
                }
            }
            let cls_ref = self.picker_class.as_ref()?;
            with_env_and_activity(&self.app, |env, _activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let obj = env
                    .call_static_method(cls, "pollPickedMedia", "()Ljava/lang/String;", &[])
                    .ok()?
                    .l()
                    .ok()?;
                if obj.is_null() {
                    return None;
                }
                let jstr = JString::from(obj);
                let s: String = env.get_string(&jstr).ok()?.into();
                if s.is_empty() { None } else { Some(s) }
            })
        }

        fn has_gallery_permission(&self) -> bool {
            let Some(cls_ref) = &self.gallery_class else {
                return false;
            };
            with_env_and_activity(&self.app, |env, activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                env.call_static_method(
                    cls,
                    "hasPermission",
                    "(Landroid/app/Activity;)Z",
                    &[JValue::Object(activity)],
                )
                .ok()?
                .z()
                .ok()
            })
            .unwrap_or(false)
        }

        fn request_gallery_permission(&self) {
            let Some(cls_ref) = &self.gallery_class else {
                return;
            };
            let _ = with_env_and_activity(&self.app, |env, activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let _ = env.call_static_method(
                    cls,
                    "requestPermission",
                    "(Landroid/app/Activity;)V",
                    &[JValue::Object(activity)],
                );
                Some(())
            });
        }

        fn open_app_settings(&self) {
            let Some(cls_ref) = &self.gallery_class else {
                return;
            };
            let _ = with_env_and_activity(&self.app, |env, activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let _ = env.call_static_method(
                    cls,
                    "openAppSettings",
                    "(Landroid/app/Activity;)V",
                    &[JValue::Object(activity)],
                );
                Some(())
            });
        }

        fn load_android_gallery(&self) {
            let Some(cls_ref) = &self.gallery_class else {
                return;
            };
            let _ = with_env_and_activity(&self.app, |env, activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let _ = env.call_static_method(
                    cls,
                    "loadRecentMedia",
                    "(Landroid/app/Activity;)V",
                    &[JValue::Object(activity)],
                );
                Some(())
            });
        }

        fn poll_android_gallery(&self) -> Option<String> {
            let cls_ref = self.gallery_class.as_ref()?;
            with_env_and_activity(&self.app, |env, _activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let obj = env
                    .call_static_method(cls, "pollGalleryList", "()Ljava/lang/String;", &[])
                    .ok()?
                    .l()
                    .ok()?;
                if obj.is_null() {
                    return None;
                }
                let jstr = JString::from(obj);
                env.get_string(&jstr).ok().map(Into::into)
            })
        }

        fn send_android_gallery_items(&self, spec_list: &str) {
            let Some(cls_ref) = &self.gallery_class else {
                return;
            };
            let _ = with_env_and_activity(&self.app, |env, activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let j_spec = env.new_string(spec_list).ok()?;
                let _ = env.call_static_method(
                    cls,
                    "prepareSelected",
                    "(Landroid/app/Activity;Ljava/lang/String;)V",
                    &[JValue::Object(activity), JValue::Object(&j_spec)],
                );
                Some(())
            });
        }

        fn open_external_media(&self, filename: &str, mime: &str) {
            let Some(cls_ref) = &self.picker_class else {
                return;
            };
            let _ = with_env_and_activity(&self.app, |env, activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let j_name = env.new_string(filename).ok()?;
                let j_mime = env.new_string(mime).ok()?;
                let _ = env.call_static_method(
                    cls,
                    "openMedia",
                    "(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;)V",
                    &[
                        JValue::Object(activity),
                        JValue::Object(&j_name),
                        JValue::Object(&j_mime),
                    ],
                );
                Some(())
            });
        }

        fn bottom_inset_dp(&self) -> f32 {
            let Some(cls_ref) = &self.ime_class else {
                return 48.0;
            };
            with_env_and_activity(&self.app, |env, activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                env.call_static_method(
                    cls,
                    "getBottomInsetDp",
                    "(Landroid/app/Activity;)F",
                    &[JValue::Object(activity)],
                )
                .ok()?
                .f()
                .ok()
            })
            .unwrap_or(48.0)
        }

        fn check_update(&self) {
            let Some(cls_ref) = &self.updater_class else {
                return;
            };
            let _ = with_env_and_activity(&self.app, |env, _activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let _ = env.call_static_method(cls, "checkLatest", "()V", &[]);
                Some(())
            });
        }

        fn poll_update_check(&self) -> Option<String> {
            let cls_ref = self.updater_class.as_ref()?;
            with_env_and_activity(&self.app, |env, _activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let obj = env
                    .call_static_method(cls, "pollCheckResult", "()Ljava/lang/String;", &[])
                    .ok()?
                    .l()
                    .ok()?;
                if obj.is_null() {
                    return None;
                }
                let jstr = JString::from(obj);
                env.get_string(&jstr).ok().map(Into::into)
            })
        }

        fn download_and_install_update(&self, url: &str) {
            let Some(cls_ref) = &self.updater_class else {
                return;
            };
            let _ = with_env_and_activity(&self.app, |env, activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let j_url = env.new_string(url).ok()?;
                let _ = env.call_static_method(
                    cls,
                    "downloadAndInstall",
                    "(Landroid/app/Activity;Ljava/lang/String;)V",
                    &[JValue::Object(activity), JValue::Object(&j_url)],
                );
                Some(())
            });
        }

        fn poll_update_progress(&self) -> Option<(i32, String)> {
            let cls_ref = self.updater_class.as_ref()?;
            with_env_and_activity(&self.app, |env, _activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let p = env
                    .call_static_method(cls, "pollDownloadProgress", "()I", &[])
                    .ok()?
                    .i()
                    .ok()?;
                if p == -1 {
                    return None;
                }
                let err = if p == -2 {
                    env.call_static_method(cls, "getDownloadError", "()Ljava/lang/String;", &[])
                        .ok()
                        .and_then(|v| v.l().ok())
                        .filter(|o| !o.is_null())
                        .and_then(|o| {
                            let js = JString::from(o);
                            env.get_string(&js).ok().map(Into::into)
                        })
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                Some((p, err))
            })
        }

        fn poll(&self) -> Option<NativeImePoll> {
            let cls_ref = self.ime_class.as_ref()?;
            with_env_and_activity(&self.app, |env, _activity| {
                let cls: &JClass<'_> = cls_ref.as_obj().into();
                let flags = env
                    .call_static_method(cls, "pollFlags", "()I", &[])
                    .ok()?
                    .i()
                    .ok()?;
                let is_open = (flags & 1) != 0;
                let submitted = (flags & 2) != 0;
                let closed = (flags & 4) != 0;
                if !is_open && !submitted && !closed {
                    return None;
                }
                let target_i = env
                    .call_static_method(cls, "getTarget", "()I", &[])
                    .ok()?
                    .i()
                    .ok()?;
                let target = match target_i {
                    1 => NativeImeTarget::Name,
                    2 => NativeImeTarget::ManualAddr,
                    3 => NativeImeTarget::Edit,
                    4 => NativeImeTarget::MsgSearch,
                    5 => NativeImeTarget::ChatSearch,
                    _ => NativeImeTarget::Chat,
                };
                let getter = if submitted {
                    "consumeSubmittedText"
                } else {
                    "getText"
                };
                let text_obj = env
                    .call_static_method(cls, getter, "()Ljava/lang/String;", &[])
                    .ok()?
                    .l()
                    .ok()?;
                let text = if text_obj.is_null() {
                    String::new()
                } else {
                    let jstr = JString::from(text_obj);
                    let s: String = env.get_string(&jstr).ok()?.into();
                    s
                };
                Some(NativeImePoll {
                    target,
                    text,
                    is_open,
                    submitted,
                    closed,
                })
            })
        }
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: android_activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;

    // Keep Wi-Fi multicast/broadcast reception alive so phones discover each other.
    let _multicast_lock = android_helpers::acquire_multicast_lock(&app);
    android_helpers::set_soft_input_adjust_resize(&app);
    if let Some(locale_tag) = android_helpers::detect_android_locale(&app) {
        crate::i18n::set_android_system_locale(&locale_tag);
    }

    let data_dir = app.internal_data_path().map(|p| p.to_path_buf());
    let settings_path = data_dir.as_ref().map(|p| p.join("langram_settings.json"));

    let native_ime = Box::new(android_helpers::AndroidNativeIme::new(app.clone()));
    android_helpers::start_bg_service(&app);
    let notifier = std::sync::Arc::new(android_helpers::AndroidNotifier::new(app.clone()));
    let notify_cb: crate::net::BgNotifyFn = {
        let n = std::sync::Arc::clone(&notifier);
        std::sync::Arc::new(move |title: &str, body: &str| {
            n.show(title, body);
        })
    };

    let app_for_cleanup = app.clone();
    let options = eframe::NativeOptions {
        event_loop_builder: Some(Box::new(move |builder| {
            builder.with_android_app(app);
        })),
        ..Default::default()
    };

    let _ = eframe::run_native(
        "LANgram",
        options,
        Box::new(move |cc| {
            Box::new(app::LanGramApp::new(
                cc,
                settings_path,
                data_dir,
                Some(native_ime),
                Some(notify_cb),
            ))
        }),
    );

    // Ensure IME dialog, foreground service, and multicast lock are released cleanly on Activity destroy.
    android_helpers::hide_ime(&app_for_cleanup);
    android_helpers::stop_bg_service(&app_for_cleanup);
    drop(_multicast_lock);
}
