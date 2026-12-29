use super::{File, Member};

// Original OpenAI Whisper weights and whisper.cpp conversion are MIT licensed.
// The runtime is the x64 CPU subset of the upstream b5907 release archive.
pub const REVISION: &str = "5359861c739e955e79d9a303bcbc70fb988958b1";
pub const RUNTIME_URL: &str = "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip";
pub const MIRROR_URL: &str = "https://github.com/w3xgroup/taskurio-models/releases/download/whisper-models-v1";

const RUNTIME_MEMBERS: &[Member] = &[
    Member { path: "whisper-cli.exe", bytes: 500736, sha256: "5d6dfed3346283b7deda6059540903c9fcffb438bdb9691dbbef8703215e74ab" },
    Member { path: "whisper.dll", bytes: 1315840, sha256: "9b97c86cc0980bf630c673916b2ab7a3f8f591bc8ed59361210d21d111b61e79" },
    Member { path: "ggml.dll", bytes: 62464, sha256: "854b3c776bf7b5dfe12dc64206a81fece241582d49adff87346b934e1f006361" },
    Member { path: "ggml-base.dll", bytes: 730112, sha256: "8d39c07aa87336605b9f635a620dca54717a05ee469a0a8360a98548c13f79f0" },
    Member { path: "ggml-cpu-x64.dll", bytes: 859136, sha256: "c693e520294a5c4c664676d32a5adbd4dd4afc737abd7f722299833d46807ad1" },
];

pub const RUNTIME: File = File {
    name: "whisper-win-x64-b5907", bytes: 9168428,
    sha256: "ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b",
    members: RUNTIME_MEMBERS,
};

const TINY_HASH: &str = "818710568da3ca15689e31a743197b520007872ff9576237bda97bd1b469c3d7";
const BASE_HASH: &str = "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898";
pub const TINY: File = File { name: "ggml-tiny-q5_1", bytes: 32152673, sha256: TINY_HASH,
    members: &[Member { path: "ggml-tiny-q5_1.bin", bytes: 32152673, sha256: TINY_HASH }] };
pub const BASE: File = File { name: "ggml-base-q5_1", bytes: 59707625, sha256: BASE_HASH,
    members: &[Member { path: "ggml-base-q5_1.bin", bytes: 59707625, sha256: BASE_HASH }] };

pub fn is_weight(file: File) -> bool { file.name == TINY.name || file.name == BASE.name }
pub fn is_runtime(file: File) -> bool { file.name == RUNTIME.name }
