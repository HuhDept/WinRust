use super::super::{File, Member};

const MEMBERS: &[Member] = &[
    Member { path: "README", bytes: 483, sha256: "94132a6f5334701d8c0b4d25ef6890f74972909d8824c6c5974c41bca0542d88" },
    Member { path: "am/final.mdl", bytes: 16098256, sha256: "ff9508e4db01d2e2375da3887973f94ef8057ee85411f4cb10a5c174ce7a4425" },
    Member { path: "conf/mfcc.conf", bytes: 155, sha256: "e3c6cae9faa5da8a5a952cede8729af15166f325bb512789ec1ad6c0fd99e97f" },
    Member { path: "conf/model.conf", bytes: 289, sha256: "330c1b50575d0c1c0402276c9cdc7a589ebd04de5d3de17695dd7e6db701da54" },
    Member { path: "graph/Gr.fst", bytes: 21818215, sha256: "0ddc8aacbc80b2e8d470060a429eb26706b2ae1d32615a499befd60cc86a0304" },
    Member { path: "graph/HCLr.fst", bytes: 12226498, sha256: "ce42fba42b99076f16bfe2892c3cab0936fb7409edba95c545be81c74f2f59e5" },
    Member { path: "graph/disambig_tid.int", bytes: 50, sha256: "de29a2e1ae927c7207d93e93687e25242f7dcdcc9d7246b092364427aca54c24" },
    Member { path: "graph/phones/word_boundary.int", bytes: 1131, sha256: "581390c44961af08d79afc2b36ac41289b219810c85c049ddf5c6de0442ea92a" },
    Member { path: "ivector/final.dubm", bytes: 168048, sha256: "71b6830ae8cbef8764ccc9a6c65943a0e80f28b32982ae4e32f2d1ff15fadf14" },
    Member { path: "ivector/final.ie", bytes: 9927287, sha256: "601057024fc8292ed8c8bd82686f254c390868024b20c4978dfc37d82529ba05" },
    Member { path: "ivector/final.mat", bytes: 44975, sha256: "81a445f1589de2251562879efd0ca55d2954d937d4ae5f653aa3f11e6fdea5ef" },
    Member { path: "ivector/global_cmvn.stats", bytes: 1081, sha256: "489e52a6f34fdf3dac2293784e6e096803c5b5387fe8ad9fbdcd03a65be8917c" },
    Member { path: "ivector/online_cmvn.conf", bytes: 95, sha256: "a2f3571754b64297cb7efb2e7ca3df61995c5a45fcbb97188f90613552bb2dfe" },
    Member { path: "ivector/splice.conf", bytes: 35, sha256: "9f0c5f7c82d18eaf25d8bce470efa9f7741f88411fe428774bc0a9bb69a24756" },
];
pub const FILE: File = File { name: "vosk-model-small-es-0.42", sha256: "09b239888f633ef2f0b4e09736e3d9936acfd810bc65d53fad45261762c6511f", bytes: 39817833, members: MEMBERS };
