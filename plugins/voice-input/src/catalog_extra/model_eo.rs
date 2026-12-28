use super::super::{File, Member};

const MEMBERS: &[Member] = &[
    Member { path: "README", bytes: 490, sha256: "dd0b360c57e94a2bcc9da9803c0542e98bf5582c41fdca6f630f55448c5b1d67" },
    Member { path: "am/final.mdl", bytes: 16131820, sha256: "0320bdd73224c2ee96b7dc1e11254fde28ed55c0f69766f42859c16c849748ff" },
    Member { path: "conf/mfcc.conf", bytes: 128, sha256: "cdb0d516e5b8886092f1d840c628107703a65b571dc3b16b888a9a3978958b96" },
    Member { path: "conf/model.conf", bytes: 289, sha256: "d8d91d310a9659fed2d89f8ea4996af6163a43c3ab008cd278e4264120551712" },
    Member { path: "graph/Gr.fst", bytes: 25355021, sha256: "83b6862ba82850c6f589405bb7c1213ef578ba3a50abc50105c1e96dae2c42bf" },
    Member { path: "graph/HCLr.fst", bytes: 15349930, sha256: "c9bb6a2b55e2523abcd6f0efbf11f057e436bcc6535568a9f0f010f30df42644" },
    Member { path: "graph/disambig_tid.int", bytes: 25, sha256: "2fcdaf8f53bde9fe9eb255eca0c093bdae5b970b0f7a8a5a59131d42b03e4e03" },
    Member { path: "graph/phones.txt", bytes: 951, sha256: "f463aaf674e88851a25fafb92b40d1366d1380761c0be97e020eec8c2eb3b700" },
    Member { path: "graph/phones/word_boundary.int", bytes: 1266, sha256: "c5fd3a8dab9153b230bce38e6f74bf5a3f267f12d3d6d851c02baba6e7e2fe21" },
    Member { path: "graph/words.txt", bytes: 1354797, sha256: "3aa0137adb14f4414ecfac3e91ebc74d3b00aad1555aa130cdf22346a9faf123" },
    Member { path: "ivector/final.dubm", bytes: 168048, sha256: "d592706a319f85f713f55792f1fbc3b979f72e084066ccf9abcac7d21d3ad514" },
    Member { path: "ivector/final.ie", bytes: 9927287, sha256: "a0b701a1eb73ca7b51f4dc92803df91248a5f7b90320ade234269e04bb5c26dd" },
    Member { path: "ivector/final.mat", bytes: 44975, sha256: "ca5f1f520f608eefc144e2787f6e589ade473d11bfdeab89fb7a71e4e2dc94d3" },
    Member { path: "ivector/global_cmvn.stats", bytes: 1071, sha256: "aa1a2d7308db1f96509da513f02d7ab7a0655a929c133366f83e9d45d7142716" },
    Member { path: "ivector/online_cmvn.conf", bytes: 0, sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855" },
    Member { path: "ivector/splice.conf", bytes: 35, sha256: "9f0c5f7c82d18eaf25d8bce470efa9f7741f88411fe428774bc0a9bb69a24756" },
];
pub const FILE: File = File { name: "vosk-model-small-eo-0.42", sha256: "4459ca908f7eae862a5975305f2a720735f5205a9884d8f559dc46fe70034636", bytes: 43839401, members: MEMBERS };
