use super::*;

fn round_trip<T: Wire + PartialEq + fmt::Debug>(value: T) {
    assert_eq!(decode::<T>(&encode(&value)), Ok(value));
}

#[test]
fn integers_text_and_lists_read_back_as_written() {
    for value in [0u32, 1, 127, 128, 300, u32::MAX] {
        round_trip(value);
    }
    for value in [0i32, -1, 1, -64, 64, i32::MIN, i32::MAX] {
        round_trip(value);
    }
    round_trip(u64::MAX);
    round_trip("héllo 日本".to_owned());
    round_trip(vec![Some('x'), None, Some('😀')]);
    round_trip((true, Bytes(vec![0, 255, 10])));
}

#[test]
fn small_numbers_take_one_byte() {
    assert_eq!(encode(&127u32), [127]);
    assert_eq!(encode(&-1i32), [1]);
    assert_eq!(encode(&300u32), [0xac, 0x02]);
}

#[test]
fn malformed_input_is_an_error_not_a_panic() {
    assert_eq!(
        decode::<u16>(&[0xff, 0xff, 0x7f]),
        Err(DecodeError::Overlong)
    );
    assert_eq!(decode::<u32>(&[0x80]), Err(DecodeError::Truncated));
    assert_eq!(decode::<String>(&[5, b'a']), Err(DecodeError::Truncated));
    assert_eq!(decode::<String>(&[1, 0xff]), Err(DecodeError::NotUtf8));
    assert_eq!(
        decode::<Vec<u8>>(&[0xff, 0xff, 0xff, 0x0f]),
        Err(DecodeError::Truncated)
    );
    assert_eq!(
        decode::<char>(&[0x80, 0xb0, 0x03]),
        Err(DecodeError::NotChar(0xd800))
    );
    assert_eq!(decode::<u8>(&[1, 2]), Err(DecodeError::LeftOver(1)));
    assert!(matches!(
        decode::<bool>(&[2]),
        Err(DecodeError::UnknownTag { .. })
    ));
}
