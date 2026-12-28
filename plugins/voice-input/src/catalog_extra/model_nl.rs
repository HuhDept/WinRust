use super::super::{File, Member};

const MEMBERS: &[Member] = &[
    Member { path: "README", bytes: 260, sha256: "fef9deeebd2b469130bd7e3cef5fb9af7045987ca7fb838a3b4dfa57187e9b4c" },
    Member { path: "am/final.mdl", bytes: 15917156, sha256: "f0c86a1b361d1d9f22870907a17c7ab5f634659f3282ec9a329f651e9141cafc" },
    Member { path: "conf/mfcc.conf", bytes: 128, sha256: "f92ba83abbdf1bdcbe5449522f3ae2903b1a2c1967188af3e14739d91d9206d2" },
    Member { path: "conf/model.conf", bytes: 289, sha256: "d8d91d310a9659fed2d89f8ea4996af6163a43c3ab008cd278e4264120551712" },
    Member { path: "graph/Gr.fst", bytes: 22507337, sha256: "487910d361da4f2e33cca9e1057a3ceb80c6feb80417d53d13049230b168b06b" },
    Member { path: "graph/HCLr.fst", bytes: 21831530, sha256: "6211eeec5667470874b185f44f086ee795bbf878030fb4e50f579c3bac4bb1ab" },
    Member { path: "graph/disambig_tid.int", bytes: 85, sha256: "d33d4a1128dcde8f0189a82af61f79da0ea100302bd2bb22963420e2539171ea" },
    Member { path: "graph/phones/word_boundary.int", bytes: 1716, sha256: "117a8ca1c6b9342eac068ef9ffeb0a21b02d4a8231635382b1a3b7668bb3475e" },
    Member { path: "ivector/final.dubm", bytes: 168048, sha256: "ca35ee06dec7671155c38d0330e2bafe929cc26227aba6838ca3a45093dec543" },
    Member { path: "ivector/final.ie", bytes: 8288887, sha256: "c460ecc48d8f4bd65817012929e33d92a569868307c18755cc2dbfa9454c8935" },
    Member { path: "ivector/final.mat", bytes: 22575, sha256: "c2551b8731eedd0da0c3467a38a139fc497bbf510e4fc0719f161d3290480661" },
    Member { path: "ivector/global_cmvn.stats", bytes: 558, sha256: "b435df35829668b8d640079c6d22d963fbf170c5334caed3c58e2b9bf6b1eb54" },
    Member { path: "ivector/online_cmvn.conf", bytes: 0, sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855" },
    Member { path: "ivector/splice.conf", bytes: 35, sha256: "9f0c5f7c82d18eaf25d8bce470efa9f7741f88411fe428774bc0a9bb69a24756" },
];
pub const FILE: File = File { name: "vosk-model-small-nl-0.22", sha256: "039811c3b829de64e4f123a9f684a53784005b212a346ac0b899dc7efce2ed0a", bytes: 40441176, members: MEMBERS };
