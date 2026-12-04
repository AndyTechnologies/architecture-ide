const _ = require('lodash');
const axios = require('axios');

const config = {
  name: "javascript-project",
  version: "1.0.0",
  dependencies: ["lodash", "axios"],
};

async function fetchData() {
  try {
    const response = await axios.get('https://api.example.com/data');
    return response.data;
  } catch (error) {
    console.error('Fetch failed:', error);
    return null;
  }
}

function processItems(items) {
  return _.chain(items)
    .filter(item => item.active)
    .map(item => ({ ...item, processed: true }))
    .value();
}

module.exports = { config, fetchData, processItems };