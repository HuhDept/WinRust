use super::super::{File, Member};

const MEMBERS: &[Member] = &[
    Member { path: "README", bytes: 252, sha256: "eaf698c00a1dd052304cd5b3c1c260bb203b31fc56c327c2ea0994a91eef5a3a" },
    Member { path: "am/final.mdl", bytes: 16057292, sha256: "6ad33dcadbda7c0d6156d22b675bfbe81f31c19a8c4dd2f8cb2a145876d4899b" },
    Member { path: "conf/mfcc.conf", bytes: 153, sha256: "463aa0c186e327380ad8e40f0fcb76e47cceddafc57f6d635bbce5589b43e23b" },
    Member { path: "conf/model.conf", bytes: 289, sha256: "dd7178da0e99fdbe489816c1e9702c3daa28e02accacc2993e0becb7af33b80c" },
    Member { path: "graph/Gr.fst", bytes: 37379891, sha256: "48e9435ab699e6e7964f9c36a3703efd37c0cbd347412fba77e5a7c6cb56f275" },
    Member { path: "graph/HCLr.fst", bytes: 43252706, sha256: "d3d3b56c376fd211668303982d3ae55c08d6d1100e5eb8587fb80997299cb455" },
    Member { path: "graph/disambig_tid.int", bytes: 35, sha256: "29bb9fc93542ce9ae7ba841d43928905be6404ca81b24d3870168cb6279be41c" },
    Member { path: "graph/phones/word_boundary.int", bytes: 1266, sha256: "c5fd3a8dab9153b230bce38e6f74bf5a3f267f12d3d6d851c02baba6e7e2fe21" },
    Member { path: "ivector/final.dubm", bytes: 168048, sha256: "afc7a118429f145afc2a36ff6ee3497a91a90c679bb9b93927693f9c7c5c03f4" },
    Member { path: "ivector/final.ie", bytes: 9927287, sha256: "4ea99dc884c083b6eb8e4982989da311cd805562a6f0bde432cd22ecf1714365" },
    Member { path: "ivector/final.mat", bytes: 44975, sha256: "a092f5b327e7ff03d4d5c1fd264ae3018af3545549e97e7b708a49a0437a49e8" },
    Member { path: "ivector/global_cmvn.stats", bytes: 1064, sha256: "ee6afb10b40fc5a02ae77d0e846d0c69857af8e6dc04ee0c4b7a36591177e96d" },
    Member { path: "ivector/online_cmvn.conf", bytes: 0, sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855" },
    Member { path: "ivector/splice.conf", bytes: 35, sha256: "9f0c5f7c82d18eaf25d8bce470efa9f7741f88411fe428774bc0a9bb69a24756" },
];
pub const FILE: File = File { name: "vosk-model-small-uz-0.22", sha256: "ffb77328df64f222a3fac6e368e0baff9dc1258f11b6b5ca5deaa82e5f688e6a", bytes: 51061189, members: MEMBERS };
