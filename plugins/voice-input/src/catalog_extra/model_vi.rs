use super::super::{File, Member};

const MEMBERS: &[Member] = &[
    Member { path: "README", bytes: 125, sha256: "35038e10d5af1ec55d0ac7865ba2bc3904d288a60dfe71cbcd452da8ccfba1ad" },
    Member { path: "am/final.mdl", bytes: 9232677, sha256: "159cf4fc17401578b7b6ee28e5f913f16a1c9a232fdfecac3168e941ee7fbd4c" },
    Member { path: "conf/mfcc.conf", bytes: 82, sha256: "42b1450e80757f2702bd640ff6c0aa4b3809610754f883bac6fd26eea2699107" },
    Member { path: "conf/model.conf", bytes: 272, sha256: "223c8edccb85b8f89a7811cb4ef47d3107b89bf3c5c27f066d5379ca683d4bc2" },
    Member { path: "graph/Gr.fst", bytes: 24998257, sha256: "f4b30ffb2888a316d5244b724707bf79ed93e3d91607c893d97cb7a4703ef46a" },
    Member { path: "graph/HCLr.fst", bytes: 10567442, sha256: "42639a7cf8e2be1b74f510af0106e690aa9a7ee73490089e0125ed6f703815db" },
    Member { path: "graph/disambig_tid.int", bytes: 65, sha256: "bb8b4dbcce6377e43846aa7c05fecfbde0a2d1cbeae840ceaa462dfb46466466" },
    Member { path: "graph/phones/word_boundary.int", bytes: 11267, sha256: "a0d228765d6512efbc33fcc7b6f6a3ec274598d08b2e666489358f790e105365" },
    Member { path: "ivector/final.dubm", bytes: 168048, sha256: "e3d7cfd040cf11dabc219332399c5eab1846cb33596d60a764cf89aed4fa91a8" },
    Member { path: "ivector/final.ie", bytes: 8288887, sha256: "f88483415363869698b99fef93c349f9b12c40daf4cbe6ba9636069388fe256f" },
    Member { path: "ivector/final.mat", bytes: 22575, sha256: "6b0f6024877d98feae6055dea684484b55b639f8577cd5283af83eae5f5814b4" },
    Member { path: "ivector/global_cmvn.stats", bytes: 538, sha256: "bb24266f03bfe29942b72bbbda6dea1e3237912b1dfe90bbcb0a0acbe5984256" },
    Member { path: "ivector/online_cmvn.conf", bytes: 95, sha256: "a2f3571754b64297cb7efb2e7ca3df61995c5a45fcbb97188f90613552bb2dfe" },
    Member { path: "ivector/splice.conf", bytes: 35, sha256: "9f0c5f7c82d18eaf25d8bce470efa9f7741f88411fe428774bc0a9bb69a24756" },
];
pub const FILE: File = File { name: "vosk-model-small-vn-0.4", sha256: "efe5c8494212110471a79befc48c79da679e5b1fc52a4ffb500222ff86d622e5", bytes: 33656337, members: MEMBERS };
