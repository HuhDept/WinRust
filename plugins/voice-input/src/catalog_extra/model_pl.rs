use super::super::{File, Member};

const MEMBERS: &[Member] = &[
    Member { path: "README", bytes: 359, sha256: "a36af4b53cb6cfae18cdd6f1fef56c2646f95fb8aa6ba3430d937f861aea10f3" },
    Member { path: "am/final.mdl", bytes: 15996292, sha256: "9c557024c480f259b88d6ec01da10082a135cbb6b54569fc057861f8e5c04a3b" },
    Member { path: "conf/mfcc.conf", bytes: 153, sha256: "6c326fea5741c2d78be12f76eb1b36ea2ace040da9e355e4cfe6bb80e5f7d5ab" },
    Member { path: "conf/model.conf", bytes: 290, sha256: "8f14cb1eeb07c762c371db648c6be688d347236155ca0f64fb13b6567a8ce81f" },
    Member { path: "graph/Gr.fst", bytes: 39605143, sha256: "1dcb8c013954ed9aab9070cb6c61bb79ce94cdfd5b084461bff2f79bc0e75f5c" },
    Member { path: "graph/HCLr.fst", bytes: 29907218, sha256: "db9cdb6e454d59a696101b077e549bf5b21927e3c3d1520fd143ff35ff0f8196" },
    Member { path: "graph/disambig_tid.int", bytes: 42, sha256: "8cc6cd795f79570efed3ba1a9235bd48b8be6e74f3e18a5b1c980ee4632b0e95" },
    Member { path: "graph/phones/word_boundary.int", bytes: 1626, sha256: "262452069835201f18fd4de64c4816a2333a54c80b4114084d75e1c4eb273836" },
    Member { path: "ivector/final.dubm", bytes: 168048, sha256: "22c8ab79f80f25d130a076f7b3003a4f4640c055ec682dacf51efa6471102abc" },
    Member { path: "ivector/final.ie", bytes: 9927287, sha256: "10584cc18a6e480beb8a342a2d4cb10d832dc4681bde1b3991cc61f695795ed2" },
    Member { path: "ivector/final.mat", bytes: 44975, sha256: "b667eab736b6c1cfa0210d42f472aa4002af6eb28b6e12b06d61b67f4f45f120" },
    Member { path: "ivector/global_cmvn.stats", bytes: 1049, sha256: "f1fbac6779ee8be5ce437b46558c198f3a98a47635309966caf9bc40f5e0165b" },
    Member { path: "ivector/online_cmvn.conf", bytes: 0, sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855" },
    Member { path: "ivector/splice.conf", bytes: 35, sha256: "9f0c5f7c82d18eaf25d8bce470efa9f7741f88411fe428774bc0a9bb69a24756" },
];
pub const FILE: File = File { name: "vosk-model-small-pl-0.22", sha256: "c4cd16498ea544f446f9e9a55cbd602b71cfe5a2b6f2b0834d81e1b6fce15f0d", bytes: 52979372, members: MEMBERS };
