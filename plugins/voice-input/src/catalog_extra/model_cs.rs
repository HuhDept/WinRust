use super::super::{File, Member};

const MEMBERS: &[Member] = &[
    Member { path: "README", bytes: 197, sha256: "339d330f4deabb608294e1125fab2326ab411d24eb35d082c30ed4f16242eac6" },
    Member { path: "am/final.mdl", bytes: 11919665, sha256: "9a909a8050f0abd5cea5a097dcbab8d141bede5aefeb5b062ea4ab4796c98596" },
    Member { path: "conf/mfcc.conf", bytes: 128, sha256: "cdb0d516e5b8886092f1d840c628107703a65b571dc3b16b888a9a3978958b96" },
    Member { path: "conf/model.conf", bytes: 289, sha256: "dd7178da0e99fdbe489816c1e9702c3daa28e02accacc2993e0becb7af33b80c" },
    Member { path: "graph/Gr.fst", bytes: 20631405, sha256: "0c3c420e4c8371a3ff1f1ca73964a747d6dff7048918325ebecc40fb36375ea0" },
    Member { path: "graph/HCLr.fst", bytes: 11819666, sha256: "dbc968458b03522bf5577fe7fe5a5d8f8dc223fe9b98084dcad56958ae2feb50" },
    Member { path: "graph/disambig_tid.int", bytes: 42, sha256: "ec293ea586f489565074285f58d5027f88431b8bf9acd584531aefc7a241833e" },
    Member { path: "graph/phones/align_lexicon.int", bytes: 2301512, sha256: "f130ba9bbc66bee2352708e2aa95949db14c2af365c683a2c9186d2d1e2aba67" },
    Member { path: "graph/phones/align_lexicon.txt", bytes: 3380791, sha256: "09f6200c44771e69341a18e48d86179b9c1794069cbed5c50cc768f0c620fd44" },
    Member { path: "graph/phones/disambig.int", bytes: 28, sha256: "4decf585d40f8c5505a58e51ad3d477503d25c06c3d1bb33b7f041e703eeceef" },
    Member { path: "graph/phones/disambig.txt", bytes: 21, sha256: "68dac9e6366dca5d7edcddcfe8d1c016d457e3b2c697ec6f4053dfe785ebee3f" },
    Member { path: "graph/phones/optional_silence.csl", bytes: 2, sha256: "06e9d52c1720fca412803e3b07c4b228ff113e303f4c7ab94665319d832bbfb7" },
    Member { path: "graph/phones/optional_silence.int", bytes: 2, sha256: "06e9d52c1720fca412803e3b07c4b228ff113e303f4c7ab94665319d832bbfb7" },
    Member { path: "graph/phones/optional_silence.txt", bytes: 4, sha256: "ebe5d1c9a1dc955e8b0e9d16062b2d6fede3ba741afdb9a6aec65810009bee11" },
    Member { path: "graph/phones/silence.csl", bytes: 36, sha256: "1d406213cfb0a47a154d2c517d8b7a03128cc22892d217b0ead039795c32fad4" },
    Member { path: "graph/phones/word_boundary.int", bytes: 1863, sha256: "e7012cca5c1046d25ae8a7590d242f08f175d02bbdd6fab933e62b0efced333a" },
    Member { path: "graph/phones/word_boundary.txt", bytes: 2163, sha256: "22b4c751d1de6e087c0df2be12781dd2dd0613018b4f0bfd0732d1da2c37d496" },
    Member { path: "ivector/final.dubm", bytes: 168048, sha256: "495aa3af829e07369d6767ac1059122ffa9a40e22f37fbf514778820c6082335" },
    Member { path: "ivector/final.ie", bytes: 19757687, sha256: "6e107379d9f197031fc37307a967aa0aa87a3c04610392666746eb587d547d4b" },
    Member { path: "ivector/final.mat", bytes: 44815, sha256: "df7102e2bc4ed1a715ca1c7fe2303204974e0ad242b5e2134731fb5b563a60a0" },
    Member { path: "ivector/global_cmvn.stats", bytes: 1025, sha256: "bef9fd102abbb4a4d84963f93122448b67459929769eefca77cb4e65210ce49c" },
    Member { path: "ivector/online_cmvn.conf", bytes: 108, sha256: "93fb4bfbc9915676e831f3cd0688c9616831ec56903dd606f972c1890cd23d97" },
    Member { path: "ivector/splice.conf", bytes: 35, sha256: "9f0c5f7c82d18eaf25d8bce470efa9f7741f88411fe428774bc0a9bb69a24756" },
];
pub const FILE: File = File { name: "vosk-model-small-cs-0.4-rhasspy", sha256: "287c3bbefc8ad67b4ab9636eecef3d62acc3719990777d03e226db5a7f19fbda", bytes: 46088666, members: MEMBERS };
