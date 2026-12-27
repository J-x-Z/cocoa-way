//! Smithay seat conformance tests live alongside the provider, not in the core.
pub use cocoa_way_core::pointer_input::*;

#[cfg(test)]
mod seat_tests {
    use super::{ConstraintKind, ConstraintSnapshot, LockAction, PointerInput};
    use smithay::input::pointer::*;
    use smithay::input::{Seat, SeatHandler, SeatState};
    use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
    use smithay::utils::{IsAlive, SERIAL_COUNTER, Serial};

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Target(u64);

    #[derive(Debug, PartialEq)]
    enum Delivered {
        Enter(u64, (f64, f64)),
        Motion(u64, (f64, f64)),
        Relative(u64, (f64, f64), u64),
        Leave(u64),
    }

    struct TestSeat {
        seats: SeatState<Self>,
        delivered: Vec<Delivered>,
    }

    impl SeatHandler for TestSeat {
        type KeyboardFocus = WlSurface;
        type PointerFocus = Target;
        type TouchFocus = WlSurface;

        fn seat_state(&mut self) -> &mut SeatState<Self> {
            &mut self.seats
        }
    }

    impl IsAlive for Target {
        fn alive(&self) -> bool {
            true
        }
    }

    macro_rules! ignore_gestures {
        ($($name:ident: $event:ty),* $(,)?) => {
            $(fn $name(&self, _: &Seat<TestSeat>, _: &mut TestSeat, _: &$event) {})*
        };
    }

    impl PointerTarget<TestSeat> for Target {
        fn enter(&self, _: &Seat<TestSeat>, state: &mut TestSeat, event: &MotionEvent) {
            state.delivered.push(Delivered::Enter(
                self.0,
                (event.location.x, event.location.y),
            ));
        }

        fn motion(&self, _: &Seat<TestSeat>, state: &mut TestSeat, event: &MotionEvent) {
            state.delivered.push(Delivered::Motion(
                self.0,
                (event.location.x, event.location.y),
            ));
        }

        fn relative_motion(
            &self,
            _: &Seat<TestSeat>,
            state: &mut TestSeat,
            event: &RelativeMotionEvent,
        ) {
            state.delivered.push(Delivered::Relative(
                self.0,
                (event.delta.x, event.delta.y),
                event.utime,
            ));
        }

        fn leave(&self, _: &Seat<TestSeat>, state: &mut TestSeat, _: Serial, _: u32) {
            state.delivered.push(Delivered::Leave(self.0));
        }

        fn button(&self, _: &Seat<TestSeat>, _: &mut TestSeat, _: &ButtonEvent) {}
        fn axis(&self, _: &Seat<TestSeat>, _: &mut TestSeat, _: AxisFrame) {}
        fn frame(&self, _: &Seat<TestSeat>, _: &mut TestSeat) {}

        ignore_gestures! {
            gesture_swipe_begin: GestureSwipeBeginEvent,
            gesture_swipe_update: GestureSwipeUpdateEvent,
            gesture_swipe_end: GestureSwipeEndEvent,
            gesture_pinch_begin: GesturePinchBeginEvent,
            gesture_pinch_update: GesturePinchUpdateEvent,
            gesture_pinch_end: GesturePinchEndEvent,
            gesture_hold_begin: GestureHoldBeginEvent,
            gesture_hold_end: GestureHoldEndEvent,
        }
    }

    fn seat() -> (TestSeat, PointerHandle<TestSeat>) {
        let mut seats = SeatState::new();
        let mut seat = seats.new_seat("in-process-pointer-test");
        let pointer = seat.add_pointer();
        (
            TestSeat {
                seats,
                delivered: Vec::new(),
            },
            pointer,
        )
    }

    fn motion(location: (f64, f64)) -> MotionEvent {
        MotionEvent {
            location: location.into(),
            serial: SERIAL_COUNTER.next_serial(),
            time: 1,
        }
    }

    #[test]
    fn locked_seat_delivers_one_relative_sample_without_moving_or_retargeting() {
        let (mut state, pointer) = seat();
        let mut input = PointerInput::<u64, Target>::default();
        pointer.motion(
            &mut state,
            Some((Target(10), (30.0, 40.0).into())),
            &motion((35.0, 47.0)),
        );
        input.record_motion(
            1,
            Some((Target(10), (30.0, 40.0))),
            pointer.current_focus().as_ref(),
        );
        input.native_acquired(input.focus().unwrap().clone());
        input.activated();
        if !input.freezes_absolute() {
            pointer.motion(
                &mut state,
                Some((Target(20), (0.0, 0.0).into())),
                &motion((500.0, 500.0)),
            );
        }
        let focus = input
            .relative_focus(Some(1), pointer.current_focus().as_ref())
            .unwrap();
        pointer.relative_motion(
            &mut state,
            Some((focus.surface.clone(), focus.origin.into())),
            &RelativeMotionEvent {
                delta: (7.0, -3.0).into(),
                delta_unaccel: (7.0, -3.0).into(),
                utime: 123_456,
            },
        );
        pointer.frame(&mut state);
        assert_eq!(pointer.current_focus(), Some(Target(10)));
        assert_eq!(pointer.current_location(), (35.0, 47.0).into());
        assert_eq!(
            state.delivered,
            vec![
                Delivered::Enter(10, (5.0, 7.0)),
                Delivered::Relative(10, (7.0, -3.0), 123_456)
            ]
        );

        assert_eq!(
            input.action(
                None,
                pointer.current_focus().as_ref(),
                ConstraintSnapshot {
                    kind: ConstraintKind::Locked,
                    active: true,
                    live: true,
                    in_region: true,
                }
            ),
            LockAction::Release
        );
        input.released(true);
        pointer.motion(&mut state, None, &motion((35.0, 47.0)));
        input.clear_focus();
        assert!(pointer.current_focus().is_none());
        assert!(
            input
                .relative_focus(Some(1), pointer.current_focus().as_ref())
                .is_none()
        );
        assert_eq!(state.delivered.last(), Some(&Delivered::Leave(10)));
    }

    #[test]
    fn smithay_click_grab_retains_recorded_owner_and_origin() {
        let (mut state, pointer) = seat();
        let mut input = PointerInput::<u64, Target>::default();
        pointer.motion(
            &mut state,
            Some((Target(10), (30.0, 40.0).into())),
            &motion((35.0, 47.0)),
        );
        input.record_motion(
            1,
            Some((Target(10), (30.0, 40.0))),
            pointer.current_focus().as_ref(),
        );
        pointer.button(
            &mut state,
            &ButtonEvent {
                button: 0x110,
                state: smithay::backend::input::ButtonState::Pressed,
                serial: SERIAL_COUNTER.next_serial(),
                time: 2,
            },
        );
        pointer.motion(
            &mut state,
            Some((Target(20), (100.0, 200.0).into())),
            &motion((105.0, 207.0)),
        );
        input.record_motion(
            2,
            Some((Target(20), (100.0, 200.0))),
            pointer.current_focus().as_ref(),
        );
        assert_eq!(pointer.current_focus(), Some(Target(10)));
        assert_eq!(input.focus().unwrap().owner, 1);
        assert_eq!(input.focus().unwrap().origin, (30.0, 40.0));
        assert_eq!(
            state.delivered.last(),
            Some(&Delivered::Motion(10, (75.0, 167.0)))
        );
        pointer.motion(
            &mut state,
            Some((Target(10), (100.0, 200.0).into())),
            &motion((105.0, 207.0)),
        );
        let (surface, origin) = pointer.grab_start_data().unwrap().focus.unwrap();
        assert_eq!(origin, (30.0, 40.0).into());
        input.record_motion(
            input.focus().unwrap().owner,
            Some((surface, (origin.x, origin.y))),
            pointer.current_focus().as_ref(),
        );
        assert_eq!(input.focus().unwrap().origin, (30.0, 40.0));
    }
}
