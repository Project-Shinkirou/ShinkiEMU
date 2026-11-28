use shinki_emu_musica_patch_tools::{
    ScLineKind, ScOpcodeCatalog, ScriptEncoding, decode_sc_literal, parse_sc_with_encoding,
};

pub fn decode_display(bytes: &[u8]) -> String {
    decode_sc_literal(&ScriptEncoding::Gbk.decode(bytes).unwrap()).unwrap()
}

pub fn display_messages(bytes: &[u8]) -> Vec<(String, String)> {
    parse_sc_with_encoding(
        bytes,
        &ScOpcodeCatalog::observed_musica(),
        ScriptEncoding::Gbk,
    )
    .unwrap()
    .lines
    .iter()
    .filter_map(|line| {
        let ScLineKind::Command { command } = &line.kind else {
            return None;
        };
        if command.opcode != "message" {
            return None;
        }
        let mut operands = command
            .raw_operands
            .splitn(4, |byte| matches!(byte, b' ' | b'\t'));
        operands.next().unwrap();
        assert_eq!(operands.next(), Some(b"".as_slice()));
        Some((
            decode_display(operands.next().unwrap()),
            decode_display(operands.next().unwrap()),
        ))
    })
    .collect()
}
