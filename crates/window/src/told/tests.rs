use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn values_from_another_thread_come_in_order_on_the_loop() {
    let mut main_loop = meridian_loop::Loop::new().unwrap();
    let (sender, receiver) = super::channel().unwrap();
    let heard = Rc::new(RefCell::new(Vec::new()));
    let kept = Rc::clone(&heard);
    let _source = receiver
        .on(move |value| kept.borrow_mut().push(value))
        .unwrap();
    std::thread::spawn(move || {
        for value in 0..100 {
            sender.send(value).unwrap();
        }
    });
    main_loop.turn_until(|| heard.borrow().len() == 100);
    assert_eq!(*heard.borrow(), (0..100).collect::<Vec<_>>());
}
