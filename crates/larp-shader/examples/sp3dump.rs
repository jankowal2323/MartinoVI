//! Prints a container's console program in SP3 text, one instruction a line with its byte
//! offset: `cargo run -p larp-shader --example sp3dump -- <file.cdxil>`. For writing rules of
//! `emit::by_hash` (replaced code) against a saved program (`LARP_SHADER_SAVE`).

fn main() {
    let path = std::env::args().nth(1).expect("usage: sp3dump <file.cdxil>");
    let bytes = std::fs::read(&path).expect("read the container");
    let c = larp_shader::Container::parse(&bytes).expect("a container");
    let dxil = c.part(larp_shader::FourCC::DXIL).expect("a DXIL part");
    for p in larp_shader::native::native_programs(dxil.data).expect("native programs") {
        let fnv = p.code.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
        println!("; stage {:?} wave64 {} vgprs {} code {} bytes fnv {fnv:#018x}", p.stage, p.wave64, p.vgprs, p.code.len());
        for i in larp_shader::gfx10::decode(&p.code).expect("decode") {
            let words: Vec<String> = i.words.iter().map(|w| format!("{w:08x}")).collect();
            println!("{:#06x}  {:<60} ; {}", i.offset, i.text(p.wave64), words.join(" "));
        }
    }
}
