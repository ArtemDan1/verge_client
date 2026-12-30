use verge_tunnel::protocol::*;

#[test]
fn frame_roundtrip() {
    let mut wire = Vec::new();
    write_frame(&mut wire, Cmd::Start as u8, b"Wi-Fi\n{}").unwrap();
    assert_eq!(&wire[..5], &[8, 0, 0, 0, 2]);
    assert_eq!(read_frame(&mut wire.as_slice()).unwrap(), (2, b"Wi-Fi\n{}".to_vec()));
}

#[test]
fn oversized_length_is_rejected_before_allocation() {
    let mut wire = (MAX_PAYLOAD + 1).to_le_bytes().to_vec();
    wire.push(1);
    let error = read_frame(&mut wire.as_slice()).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    assert!(write_frame(&mut Vec::new(), 1, &vec![0; MAX_PAYLOAD as usize + 1]).is_err());
}

#[test]
fn truncated_frame_is_error() {
    let mut wire = Vec::new();
    write_frame(&mut wire, 1, b"hello").unwrap();
    wire.truncate(wire.len() - 1);
    assert!(read_frame(&mut wire.as_slice()).is_err());
}
