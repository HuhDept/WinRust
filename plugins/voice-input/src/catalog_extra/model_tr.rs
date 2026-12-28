use super::super::{File, Member};

const MEMBERS: &[Member] = &[
    Member { path: "Gr.fst", bytes: 22638543, sha256: "b0611e9818dcdaea7e51f13ed6ee0abf0a7865ea65e0a4a54b8286e200c759f0" },
    Member { path: "HCLr.fst", bytes: 14343546, sha256: "5191cc99a52b8f79a783a612ffbcbcae6e640ee171c1c500fccdd98f03cb17c8" },
    Member { path: "README", bytes: 15, sha256: "4b76b761e390454df561f0c9fc47116f32f5d0ae041010697dbc019407f24050" },
    Member { path: "disambig_tid.int", bytes: 35, sha256: "fef531486c5f4899fa68d6ef75c6d6decb57adfa371021e601b3d45cc5e29f4e" },
    Member { path: "final.mdl", bytes: 13304273, sha256: "229b73463581b05a60609e5e54d3c6bb84973a37c5055218d2c587e85b2dbfd8" },
    Member { path: "ivector/final.dubm", bytes: 168048, sha256: "9e86190477f50741674b4c57269fcafc3f6b26b7f3cc7dc1c6c172ef1297ba04" },
    Member { path: "ivector/final.ie", bytes: 8288887, sha256: "952cabf753b82d2d2686f473ac4f60776d65120f198a90cbbd469a39f9d0b9d5" },
    Member { path: "ivector/final.mat", bytes: 22575, sha256: "f9527f42cfa22bacc8134177b8d77078d7c2b850c187809c5238d6bfd3665a2e" },
    Member { path: "ivector/global_cmvn.stats", bytes: 550, sha256: "8ded5e19b6ca89744c8cc5002ea3de55910fca18b15bec0be4badbb4e973575f" },
    Member { path: "ivector/online_cmvn.conf", bytes: 95, sha256: "a2f3571754b64297cb7efb2e7ca3df61995c5a45fcbb97188f90613552bb2dfe" },
    Member { path: "ivector/splice.conf", bytes: 35, sha256: "9f0c5f7c82d18eaf25d8bce470efa9f7741f88411fe428774bc0a9bb69a24756" },
    Member { path: "mfcc.conf", bytes: 82, sha256: "42b1450e80757f2702bd640ff6c0aa4b3809610754f883bac6fd26eea2699107" },
    Member { path: "word_boundary.int", bytes: 1311, sha256: "876fef2ab58a0aedc814fb7032fd6a1d3ec3b58825dfcba0657f542d2423b5e2" },
];
pub const FILE: File = File { name: "vosk-model-small-tr-0.3", sha256: "8c8d07cec1bce31add14967c16891c84152cdf76d391e33c08278119b9ea96e5", bytes: 36855784, members: MEMBERS };
