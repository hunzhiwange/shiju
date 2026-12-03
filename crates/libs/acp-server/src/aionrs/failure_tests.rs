use super::*;

#[test]
fn aionrs_protocol_reasons_survive_only_as_closed_adapter_constants() {
    for reason in [
        Reason::Read,
        Reason::Eof,
        Reason::OversizedFrame,
        Reason::InvalidFrame,
        Reason::FrameTimeout,
        Reason::TurnIdentity,
        Reason::SupplierError,
        Reason::UnexpectedEvent,
    ] {
        assert_eq!(public_message(&failure(reason)), reason.message());
    }
}

#[test]
fn aionrs_protocol_diagnostics_never_forward_payloads_or_prefixed_error_strings() {
    for message in
        ["private-provider-payload", "aionrs protocol failure: eof private-provider-payload"]
    {
        assert_eq!(
            public_message(&BackendError::Internal(message.into())),
            "aionrs session terminated after a protocol failure"
        );
    }
    assert_eq!(
        public_message(&BackendError::InvalidRequest("private-tool-arguments".into())),
        "aionrs session terminated after a protocol failure"
    );
}
