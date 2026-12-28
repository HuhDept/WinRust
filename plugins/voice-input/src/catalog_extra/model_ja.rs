use super::super::{File, Member};

const MEMBERS: &[Member] = &[
    Member { path: "README", bytes: 499, sha256: "258b3b4f34f943d317b0fbca0778cb2669a19e0df84bece557daac8f0c58d6fc" },
    Member { path: "am/final.mdl", bytes: 16061359, sha256: "1df788e2c183f7fb2474c876b987e28ce40cb198db4b1c2dcf094d9b8e3d44e2" },
    Member { path: "conf/mfcc.conf", bytes: 128, sha256: "cdb0d516e5b8886092f1d840c628107703a65b571dc3b16b888a9a3978958b96" },
    Member { path: "conf/model.conf", bytes: 289, sha256: "d8d91d310a9659fed2d89f8ea4996af6163a43c3ab008cd278e4264120551712" },
    Member { path: "graph/Gr.fst", bytes: 30893295, sha256: "4f75f879f5c96b3a5983f8aa1b2df6e4c6f05a845d332d7f2cf410a64f095011" },
    Member { path: "graph/HCLr.fst", bytes: 37684266, sha256: "c0bd905b506cce18ee6a46d0a13d3c8a3310fc7b4a6b76dd99e924ed691cddf9" },
    Member { path: "graph/disambig_tid.int", bytes: 637, sha256: "af6cd4863c1951e2b0e61f687eac1cac03fc24993f839a9cefab643a83f3470e" },
    Member { path: "graph/phones.txt", bytes: 2251, sha256: "a68f13d4d54a09c05326ec0610ceb2fee0ae59353546630926a44272b94581ea" },
    Member { path: "graph/phones/word_boundary.int", bytes: 1761, sha256: "da199d9c991e0e84681ddbb34627b915b26302d50a8fdaa23c51e2bc3a50b5c3" },
    Member { path: "graph/words.txt", bytes: 4066944, sha256: "26f18f875e172b710740926eb1c2692c790a1fee68be5f314b1f8c99f9bf2fc6" },
    Member { path: "ivector/final.dubm", bytes: 168048, sha256: "ebae597e7674342d09ae0d73222260e5fbf0e3d352a3135168d1ca44189029c0" },
    Member { path: "ivector/final.ie", bytes: 9927287, sha256: "71eb575f7d31721c09b1a82d58d8b5c233f73629129df864a30dba206bd25f66" },
    Member { path: "ivector/final.mat", bytes: 44975, sha256: "4daa60ee31233f147fcc3b17a559bff5112ada7c14fbb20266e6748bc6ba9684" },
    Member { path: "ivector/global_cmvn.stats", bytes: 1079, sha256: "5ce41441eaa105e0ab07e51ffb37a738a085a96aac3d9431a924de8dc7738ea7" },
    Member { path: "ivector/online_cmvn.conf", bytes: 0, sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855" },
    Member { path: "ivector/splice.conf", bytes: 35, sha256: "9f0c5f7c82d18eaf25d8bce470efa9f7741f88411fe428774bc0a9bb69a24756" },
];
pub const FILE: File = File { name: "vosk-model-small-ja-0.22", sha256: "efa092d280153a77615e9e0c7d7283e93e600de3d19d3bec686c57ef19d52eac", bytes: 49704573, members: MEMBERS };
