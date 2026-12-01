// Tests reach no host but this machine: a request to any other fails, so a test that
// depends on the network fails here instead of passing or flaking with it.
// A browser-like environment without fetch's Request (jsdom) cannot load nock: nothing is done there.
if (typeof Request !== "undefined") {
  const nock = require("nock");

  nock.disableNetConnect();
  nock.enableNetConnect((host) => /^(localhost|127\.0\.0\.1|\[?::1\]?)(:\d+)?$/.test(host));
  // the next test file in this process loads its own nock onto the same http module
  afterAll(() => nock.restore());
}
