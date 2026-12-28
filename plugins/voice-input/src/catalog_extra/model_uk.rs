use super::super::{File, Member};

const MEMBERS: &[Member] = &[
    Member { path: "COPYING", bytes: 10173, sha256: "bb618af833c817ab01c1564bd3ec75ba4b4f9cf30910a4a2168e30a674ee8cc6" },
    Member { path: "am/final.mdl", bytes: 22163394, sha256: "13300029ec57992bb0c0b25063e2103823329b0e00260e07b1a67f444c0ef6ba" },
    Member { path: "conf/mfcc.conf", bytes: 693, sha256: "274d4d8ff33c5783a5ff208ba82e8b6216e95854fa881cc2579945e9fd25f24f" },
    Member { path: "conf/model.conf", bytes: 289, sha256: "facb8b258fea4707b755b4a314bd91e22615180c668c4d494415bf6930a18b0e" },
    Member { path: "graph/Gr.fst", bytes: 83874673, sha256: "6188412a28b164a543f0f287751738479987cdfc201c24dba05f2c8b3710f000" },
    Member { path: "graph/HCLr.fst", bytes: 263833194, sha256: "c44755aca6b54a5e97f9bb2e13f087b6cd18869a52c2e8ab033ce9d409b98be3" },
    Member { path: "graph/disambig_tid.int", bytes: 72, sha256: "9d8dc448fc4ee07dd763af28acf360a907448d66d65e646f5a929c71a74add90" },
    Member { path: "graph/phones/word_boundary.int", bytes: 4281, sha256: "448ad28cfbd8cf5329407c4ef34abbaeda5cc42904fdd1dcd84722d961501ba7" },
    Member { path: "graph/words.txt", bytes: 46483931, sha256: "9405808ebe3356d8179830e1ae66671cbcc18e6af19d90776ce01a5bf6eb8fff" },
    Member { path: "ivector/final.dubm", bytes: 168048, sha256: "dab6cddaf21611816343ce130bdd3060b1a461388e8f9dda47fbc3deff14e3a3" },
    Member { path: "ivector/final.ie", bytes: 19757687, sha256: "7dccf49ea02201593d2e52797a94555aef4456902c7d96ea2513fb079005fb7b" },
    Member { path: "ivector/final.mat", bytes: 44975, sha256: "92b3af4ae0e077041492a2f1bea51e20b5cb71e3d30d445af74fe050e301824b" },
    Member { path: "ivector/global_cmvn.stats", bytes: 1079, sha256: "bf866d4721dce0db6aaa028438c489255c423dcab468a3c5cf8060462a3676b7" },
    Member { path: "ivector/online_cmvn.conf", bytes: 95, sha256: "a2f3571754b64297cb7efb2e7ca3df61995c5a45fcbb97188f90613552bb2dfe" },
    Member { path: "ivector/splice.conf", bytes: 35, sha256: "9f0c5f7c82d18eaf25d8bce470efa9f7741f88411fe428774bc0a9bb69a24756" },
    Member { path: "ivector/splice_opts", bytes: 35, sha256: "0c7038d5c0dda2b307d27fc9f6aaef3eda2257bfdbce95f333e2077a5ff0a222" },
];
pub const FILE: File = File { name: "vosk-model-small-uk-v3-small", sha256: "ee05b6a8c796c53c61cd1c821d38e897e5bd67b4d691d8797ec8f9e5100d4247", bytes: 143914407, members: MEMBERS };
