// Tests reach no host but this machine: a request to any other fails, so a test that
// depends on the network fails here instead of passing or flaking with it.
import nock from "nock";

nock.disableNetConnect();
nock.enableNetConnect((host) => /^(localhost|127\.0\.0\.1|\[?::1\]?)(:\d+)?$/.test(host));
